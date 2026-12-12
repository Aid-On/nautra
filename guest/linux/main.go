// SPDX-License-Identifier: Apache-2.0
package main

import (
	"bufio"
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
)

const root = "/data/rootfs"

type config struct {
	CA  string      `json:"ca"`
	Env [][2]string `json:"env"`
	program
	Ports  []int `json:"ports"`
	Stdin  bool  `json:"stdin"`
	Mounts []struct {
		From string `json:"from"`
		To   string `json:"to"`
	} `json:"mounts"`
}

var (
	link  = newLink()
	mu    sync.Mutex
	conns = map[uint32]*Conn{}
	next  uint32
	names = map[string]net.IP{}
	byIP  = map[string]string{}
)

func main() {
	switch {
	case len(os.Args) > 2 && os.Args[1] == "unpack":
		end(1, unpack(os.Args[2:]))
	case len(os.Args) > 1 && os.Args[1] == "wait":
		end(1, leaveWaiting(os.Args[2:]))
	case len(os.Args) > 1 && os.Args[1] == "waiting":
		os.Exit(wait(os.Args[2:]))
	default:
		if err := prepare(); err != nil {
			end(125, err)
		}
		link.Connect(os.Stdin, os.Stdout)
		c, err := configured()
		if err != nil {
			end(125, err)
		}
		os.Exit(finish(begin(c.program, c.Env, c.Stdin)))
	}
}

func end(code int, err error) {
	if err == nil {
		os.Exit(0)
	}
	fmt.Fprintln(os.Stderr, "nautra-guest:", err)
	os.Exit(code)
}

// prepare does what is the same for every run of an image.
func prepare() (err error) {
	if rootDir, err = os.OpenRoot(root); err != nil {
		return err
	}
	for _, dir := range []string{"proc", "dev", "etc"} {
		rootDir.Mkdir(dir, 0o755)
	}
	if err := syscall.Mount("proc", root+"/proc", "proc", 0, ""); err != nil {
		return err
	}
	if err := syscall.Mount("/dev", root+"/dev", "", syscall.MS_BIND, ""); err != nil {
		return err
	}
	rootDir.Remove("etc/resolv.conf")
	return errors.Join(rootDir.WriteFile("etc/resolv.conf", []byte("nameserver 127.0.0.1\n"), 0o644), loopbackUp(), serveNames(), listen(80), listen(443))
}

var listening = map[int]bool{}

func listen(port int) error {
	if listening[port] {
		return nil
	}
	listening[port] = true
	l, err := net.Listen("tcp4", fmt.Sprintf(":%d", port))
	if err == nil {
		go accept(l, port)
	}
	return err
}

// configured takes what the host says of this run, and does what is asked.
func configured() (c config, err error) {
	f, err := link.Recv()
	if err != nil || f.Kind != Config || json.Unmarshal(f.Body, &c) != nil {
		return c, errors.New("no configuration")
	}
	for _, m := range c.Mounts {
		if err := rootDir.MkdirAll(strings.Trim(m.To, "/"), 0o755); err != nil {
			return c, fmt.Errorf("mount %s: %w", m.To, err)
		}
		if err := syscall.Mount(m.From, root+"/"+strings.Trim(m.To, "/"), "", syscall.MS_BIND, ""); err != nil {
			return c, fmt.Errorf("mount %s: %w", m.To, err)
		}
	}
	for _, p := range c.Ports {
		if err := listen(p); err != nil {
			return c, err
		}
	}
	os.WriteFile(root+bundle, []byte(c.CA), 0o644)
	for _, p := range []string{"/etc/ssl/certs/ca-certificates.crt", "/etc/ssl/cert.pem", "/etc/pki/tls/certs/ca-bundle.crt"} {
		f, err := rootDir.OpenFile(strings.TrimPrefix(p, "/"), os.O_APPEND|os.O_WRONLY, 0)
		if err == nil {
			f.WriteString("\n" + c.CA)
			f.Close()
		}
	}
	go receive()
	return c, nil
}

const bundle = "/etc/nautra-ca.pem"

// running is a program that was started, or why none was.
type running struct {
	cmd   *exec.Cmd
	stdin os.FileInfo
	code  int
	why   string
}

func begin(p program, env [][2]string, stdin bool) running {
	cmd := &exec.Cmd{}
	cmd.Env = []string{"PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"}
	for _, n := range []string{"SSL_CERT_FILE", "CURL_CA_BUNDLE", "REQUESTS_CA_BUNDLE", "NODE_EXTRA_CA_CERTS", "GIT_SSL_CAINFO"} {
		cmd.Env = append(cmd.Env, n+"="+bundle)
	}
	for _, e := range env {
		cmd.Env = append(cmd.Env, e[0]+"="+e[1])
	}
	cmd.Stdout, cmd.Stderr = stream(Stdout), stream(Stderr)
	r := running{cmd: cmd}
	if stdin {
		from, to, err := os.Pipe()
		if err != nil {
			return running{code: 125, why: err.Error()}
		}
		defer from.Close()
		r.stdin, _ = from.Stat()
		cmd.Stdin = from
		go feed(to)
	}
	begun := make(chan bool)
	go func() {
		r.code, r.why = p.begin(cmd)
		close(begun)
	}()
	<-begun
	return r
}

// finish waits for a program's end and tells the host of it.
func finish(r running) int {
	code := r.code
	if code != 0 {
		link.Send(Stderr, 0, []byte("nautra: "+r.why+"\n"))
	} else if err := r.cmd.Wait(); err != nil {
		code = 127
		var e *exec.ExitError
		if errors.As(err, &e) {
			code = e.ExitCode()
			if by, ok := e.Sys().(syscall.WaitStatus); ok && by.Signaled() {
				code = 128 + int(by.Signal())
			}
		} else {
			link.Send(Stderr, 0, []byte("nautra-guest: "+err.Error()+"\n"))
		}
	}
	link.Send(Exit, uint32(code), nil)
	return code
}

var rootDir *os.Root

var input = newConn(nil, 0)

func feed(to io.WriteCloser) {
	io.Copy(to, input)
	to.Close()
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
		w := newConn(link, id)
		conns[id] = w
		mu.Unlock()
		if name == "" {
			c.Close()
			continue
		}
		link.Send(Open, id, []byte(fmt.Sprintf("%s:%d", name, port)))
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
		if f.Kind == Input {
			input.Feed(f.Body)
			continue
		}
		if f.Kind == NoMore {
			input.End()
			continue
		}
		taken := 0
		if f.Kind == Taken && len(f.Body) == 4 {
			taken = int(binary.BigEndian.Uint32(f.Body))
		}
		mu.Lock()
		c := conns[f.ID]
		if f.Kind == Close {
			delete(conns, f.ID)
		}
		mu.Unlock()
		if c == nil {
			continue
		}
		switch f.Kind {
		case Data:
			c.Feed(f.Body)
		case Taken:
			c.Give(taken)
		case Close:
			c.End()
		}
	}
}

const (
	Open   = 'O'
	Data   = 'D'
	Close  = 'C'
	Stdout = '1'
	Stderr = '2'
	Exit   = 'X'
	Config = 'G'
	Input  = 'I'
	NoMore = 'E'
	Taken  = 'W'
)

const window = 256 << 10

const maxFrame = 64 << 10

type Frame struct {
	Kind byte
	ID   uint32
	Body []byte
}

type Link struct {
	r  *bufio.Reader
	w  io.Writer
	mu sync.Mutex
	// Once it is, frames are sent as they come.
	connected *sync.Cond
}

func newLink() *Link {
	l := &Link{}
	l.connected = sync.NewCond(&l.mu)
	return l
}

// Connect joins the link to the host. What is sent before waits for it.
func (l *Link) Connect(r io.Reader, w io.Writer) {
	l.mu.Lock()
	l.r, l.w = bufio.NewReader(r), w
	l.mu.Unlock()
	l.connected.Broadcast()
}

func (l *Link) Send(kind byte, id uint32, body []byte) error {
	for {
		n := min(len(body), maxFrame)
		b := make([]byte, 9+n)
		b[0] = kind
		binary.BigEndian.PutUint32(b[1:], id)
		binary.BigEndian.PutUint32(b[5:], uint32(n))
		copy(b[9:], body[:n])
		l.mu.Lock()
		for l.w == nil {
			l.connected.Wait()
		}
		_, err := l.w.Write(b)
		l.mu.Unlock()
		if err != nil {
			return err
		}
		if body = body[n:]; len(body) == 0 {
			return nil
		}
	}
}

func (l *Link) Recv() (Frame, error) {
	var h [9]byte
	if _, err := io.ReadFull(l.r, h[:]); err != nil {
		return Frame{}, err
	}
	n := binary.BigEndian.Uint32(h[5:])
	if n > maxFrame {
		return Frame{}, fmt.Errorf("frame of %d bytes", n)
	}
	b := make([]byte, n)
	_, err := io.ReadFull(l.r, b)
	return Frame{h[0], binary.BigEndian.Uint32(h[1:]), b}, err
}

type Conn struct {
	link *Link
	id   uint32
	mu   sync.Mutex
	cond *sync.Cond
	buf  []byte
	eof  bool
	room int
	took int
	once sync.Once
}

func newConn(l *Link, id uint32) *Conn {
	c := &Conn{link: l, id: id, room: window}
	c.cond = sync.NewCond(&c.mu)
	return c
}

func (c *Conn) Feed(b []byte) {
	c.mu.Lock()
	c.buf = append(c.buf, b...)
	c.mu.Unlock()
	c.cond.Broadcast()
}

func (c *Conn) End() {
	c.mu.Lock()
	c.eof = true
	c.mu.Unlock()
	c.cond.Broadcast()
}

func (c *Conn) Read(p []byte) (int, error) {
	c.mu.Lock()
	for len(c.buf) == 0 && !c.eof {
		c.cond.Wait()
	}
	if len(c.buf) == 0 {
		c.mu.Unlock()
		return 0, io.EOF
	}
	n := copy(p, c.buf)
	c.buf = c.buf[n:]
	c.took += n
	told := 0
	if c.took >= window/4 {
		told, c.took = c.took, 0
	}
	c.mu.Unlock()
	if told > 0 {
		link.Send(Taken, c.id, binary.BigEndian.AppendUint32(nil, uint32(told)))
	}
	return n, nil
}

func (c *Conn) Give(n int) {
	c.mu.Lock()
	c.room = min(c.room+n, window)
	c.mu.Unlock()
	c.cond.Broadcast()
}

func (c *Conn) Write(p []byte) (int, error) {
	sent := 0
	for sent < len(p) {
		c.mu.Lock()
		for c.room == 0 && !c.eof {
			c.cond.Wait()
		}
		if c.eof {
			c.mu.Unlock()
			return sent, io.ErrClosedPipe
		}
		n := min(len(p)-sent, c.room, maxFrame)
		c.room -= n
		c.mu.Unlock()
		if err := c.link.Send(Data, c.id, p[sent:sent+n]); err != nil {
			return sent, err
		}
		sent += n
	}
	return sent, nil
}

func (c *Conn) Close() error {
	c.once.Do(func() { c.link.Send(Close, c.id, nil) })
	c.End()
	return nil
}
