// SPDX-License-Identifier: Apache-2.0
package main

import (
	"encoding/binary"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"os/exec"
	"strings"
	"sync"
	"syscall"
	"unsafe"

	"github.com/Aid-On/nautra/experiments/linux/wire"
)

const root = "/data/rootfs"

type config struct {
	CA   string   `json:"ca"`
	Env  []string `json:"env"`
	Args []string `json:"args"`
}

var (
	link  *wire.Link
	mu    sync.Mutex
	conns = map[uint32]*wire.Conn{}
	next  uint32
	names = map[string]net.IP{}
	byIP  = map[string]string{}
)

func main() {
	link = wire.New(os.Stdin, os.Stdout)
	f, err := link.Recv()
	var c config
	if err != nil || f.Kind != wire.Config || json.Unmarshal(f.Body, &c) != nil {
		fmt.Fprintln(os.Stderr, "nautra-guest: no configuration")
		os.Exit(125)
	}
	if err := errors.Join(loopbackUp(), prepare(), serveNames()); err != nil {
		fmt.Fprintln(os.Stderr, "nautra-guest:", err)
		os.Exit(125)
	}
	for _, p := range []int{80, 443} {
		l, err := net.Listen("tcp4", fmt.Sprintf(":%d", p))
		if err != nil {
			fmt.Fprintln(os.Stderr, "nautra-guest:", err)
			os.Exit(125)
		}
		go accept(l, p)
	}
	go receive()
	os.Exit(run(c))
}

func run(c config) int {
	bundle := "/etc/nautra-ca.pem"
	os.WriteFile(root+bundle, []byte(c.CA), 0o644)
	for _, p := range []string{"/etc/ssl/certs/ca-certificates.crt", "/etc/ssl/cert.pem", "/etc/pki/tls/certs/ca-bundle.crt"} {
		f, err := rootDir.OpenFile(strings.TrimPrefix(p, "/"), os.O_APPEND|os.O_WRONLY, 0)
		if err == nil {
			f.WriteString("\n" + c.CA)
			f.Close()
		}
	}
	cmd := &exec.Cmd{Path: "/bin/sh", Args: append([]string{"sh", "-c", `exec "$@"`, "sh"}, c.Args...), Dir: "/"}
	cmd.SysProcAttr = &syscall.SysProcAttr{Chroot: root}
	cmd.Env = append([]string{"PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "HOME=/root"}, c.Env...)
	for _, n := range []string{"SSL_CERT_FILE", "CURL_CA_BUNDLE", "REQUESTS_CA_BUNDLE", "NODE_EXTRA_CA_CERTS", "GIT_SSL_CAINFO"} {
		cmd.Env = append(cmd.Env, n+"="+bundle)
	}
	cmd.Stdout, cmd.Stderr = stream(wire.Stdout), stream(wire.Stderr)
	code := 0
	if err := cmd.Run(); err != nil {
		code = 127
		var e *exec.ExitError
		if errors.As(err, &e) {
			code = e.ExitCode()
		} else {
			link.Send(wire.Stderr, 0, []byte("nautra-guest: "+err.Error()+"\n"))
		}
	}
	link.Send(wire.Exit, uint32(code), nil)
	return code
}

var rootDir *os.Root

func prepare() (err error) {
	if rootDir, err = os.OpenRoot(root); err != nil {
		return err
	}
	rootDir.Mkdir("proc", 0o755)
	rootDir.Mkdir("dev", 0o755)
	if err := syscall.Mount("proc", root+"/proc", "proc", 0, ""); err != nil {
		return err
	}
	if err := syscall.Mount("/dev", root+"/dev", "", syscall.MS_BIND, ""); err != nil {
		return err
	}
	rootDir.Remove("etc/resolv.conf")
	return rootDir.WriteFile("etc/resolv.conf", []byte("nameserver 127.0.0.1\n"), 0o644)
}

type stream byte

func (s stream) Write(p []byte) (int, error) { return len(p), link.Send(byte(s), 0, p) }

func loopbackUp() error {
	s, err := syscall.Socket(syscall.AF_INET, syscall.SOCK_DGRAM, 0)
	if err != nil {
		return err
	}
	defer syscall.Close(s)
	var r [40]byte
	copy(r[:], "lo")
	binary.LittleEndian.PutUint16(r[16:], syscall.IFF_UP|syscall.IFF_RUNNING)
	if _, _, e := syscall.Syscall(syscall.SYS_IOCTL, uintptr(s), syscall.SIOCSIFFLAGS, uintptr(unsafe.Pointer(&r))); e != 0 {
		return fmt.Errorf("lo: %w", e)
	}
	return nil
}

func address(name string) net.IP {
	mu.Lock()
	defer mu.Unlock()
	if ip, ok := names[name]; ok {
		return ip
	}
	n := len(names) + 1
	if n > 65000 {
		return nil
	}
	ip := net.IPv4(127, 64, byte(n>>8), byte(n)).To4()
	names[name], byIP[ip.String()] = ip, name
	return ip
}

func serveNames() error {
	u, err := net.ListenPacket("udp4", "127.0.0.1:53")
	if err != nil {
		return err
	}
	go func() {
		b := make([]byte, 1500)
		for {
			n, from, err := u.ReadFrom(b)
			if err != nil {
				return
			}
			if a := answer(b[:n]); a != nil {
				u.WriteTo(a, from)
			}
		}
	}()
	return nil
}

func answer(q []byte) []byte {
	if len(q) < 17 {
		return nil
	}
	i, labels := 12, []string{}
	for i < len(q) && q[i] != 0 {
		n := int(q[i])
		if n > 63 || i+1+n >= len(q) {
			return nil
		}
		labels = append(labels, string(q[i+1:i+1+n]))
		i += 1 + n
	}
	if i+5 > len(q) {
		return nil
	}
	kind := binary.BigEndian.Uint16(q[i+1:])
	out := append([]byte{}, q[:i+5]...)
	out[2], out[3] = 0x81, 0x80
	copy(out[4:12], []byte{0, 1, 0, 0, 0, 0, 0, 0})
	if kind == 1 {
		if ip := address(strings.ToLower(strings.Join(labels, "."))); ip != nil {
			out[7] = 1
			out = append(out, 0xc0, 12, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4)
			out = append(out, ip...)
		}
	}
	return out
}

func accept(l net.Listener, port int) {
	for {
		c, err := l.Accept()
		if err != nil {
			return
		}
		mu.Lock()
		name := byIP[c.LocalAddr().(*net.TCPAddr).IP.String()]
		next++
		id := next
		w := wire.NewConn(link, id)
		conns[id] = w
		mu.Unlock()
		if name == "" {
			c.Close()
			continue
		}
		link.Send(wire.Open, id, []byte(fmt.Sprintf("%s:%d", name, port)))
		go func() { io.Copy(w, c); w.Close() }()
		go func() { io.Copy(c, w); c.Close() }()
	}
}

func receive() {
	for {
		f, err := link.Recv()
		if err != nil {
			return
		}
		mu.Lock()
		c := conns[f.ID]
		if f.Kind == wire.Close {
			delete(conns, f.ID)
		}
		mu.Unlock()
		if c == nil {
			continue
		}
		switch f.Kind {
		case wire.Data:
			c.Feed(f.Body)
		case wire.Close:
			c.End()
		}
	}
}
