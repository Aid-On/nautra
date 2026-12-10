// SPDX-License-Identifier: Apache-2.0
package main

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/hex"
	"encoding/json"
	"encoding/pem"
	"flag"
	"fmt"
	"io"
	"log"
	"math/big"
	"net"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/Aid-On/nautra/experiments/linux/wire"
)

type list []string

func (l *list) String() string     { return strings.Join(*l, ",") }
func (l *list) Set(s string) error { *l = append(*l, s); return nil }

type secret struct{ name, host, value, placeholder string }

type run struct {
	link    *wire.Link
	granted map[string]bool
	secrets []secret
	resolve map[string]string
	out     *http.Transport
	ca      *x509.Certificate
	key     *ecdsa.PrivateKey
	audit   io.Writer
	mu      sync.Mutex
	certs   map[string]*tls.Certificate
	conns   map[uint32]*wire.Conn
}

func main() {
	var secrets, allow, resolve, env list
	flag.Var(&secrets, "secret", "NAME@HOST")
	flag.Var(&allow, "allow-net", "HOST:PORT")
	flag.Var(&env, "e", "KEY=VALUE")
	flag.Var(&resolve, "test-resolve", "HOST:PORT=ADDRESS, for tests")
	testCA := flag.String("test-upstream-ca", "", "a PEM file, for tests")
	audit := flag.String("audit", "", "file")
	runner := flag.String("unkernel-rs", "unkernel-rs", "the unkernel-rs binary")
	guest := flag.String("guest", "", "directory holding nautra-guest")
	flag.Parse()
	log.SetFlags(0)
	if flag.NArg() < 2 {
		log.Fatal("usage: host [options] DISK COMMAND...")
	}
	r := &run{granted: map[string]bool{}, resolve: map[string]string{}, certs: map[string]*tls.Certificate{}, conns: map[uint32]*wire.Conn{}, audit: io.Discard}
	for _, a := range allow {
		r.granted[strings.ToLower(a)] = true
	}
	for _, s := range resolve {
		k, v, _ := strings.Cut(s, "=")
		r.resolve[k] = v
	}
	for _, s := range secrets {
		name, host, ok := strings.Cut(s, "@")
		v := os.Getenv(name)
		if !ok || v == "" {
			log.Fatalf("--secret %s: no host, or the variable is empty", name)
		}
		b := make([]byte, 16)
		rand.Read(b)
		p := "nautra-secret-" + hex.EncodeToString(b)
		r.secrets = append(r.secrets, secret{name, strings.ToLower(host), v, p})
		r.granted[strings.ToLower(host)+":443"] = true
		env = append(env, name+"="+p)
	}
	if *audit != "" {
		f, err := os.OpenFile(*audit, os.O_CREATE|os.O_WRONLY|os.O_APPEND, 0o600)
		check(err)
		defer f.Close()
		r.audit = f
	}
	r.authority()
	pool, err := x509.SystemCertPool()
	check(err)
	if *testCA != "" {
		b, err := os.ReadFile(*testCA)
		check(err)
		pool.AppendCertsFromPEM(b)
	}
	r.out = &http.Transport{DialContext: r.dial, TLSClientConfig: &tls.Config{RootCAs: pool}, ForceAttemptHTTP2: true, DisableCompression: true}

	dir, err := filepath.Abs(*guest)
	check(err)
	cmd := exec.Command(*runner, "wrap-mcp", "--distro", "none", "--offline", "-m", dir+":/nautra:ro", "--disk", flag.Arg(0), "--disk-snapshot", "--", "/nautra/nautra-guest")
	in, err := cmd.StdinPipe()
	check(err)
	o, err := cmd.StdoutPipe()
	check(err)
	var noise bytes.Buffer
	cmd.Stderr = &noise
	check(cmd.Start())
	r.link = wire.New(o, in)
	doc, _ := json.Marshal(map[string]any{"ca": string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: r.ca.Raw})), "env": []string(env), "args": flag.Args()[1:]})
	check(r.link.Send(wire.Config, 0, doc))
	code, ok := r.serve()
	in.Close()
	cmd.Process.Kill()
	cmd.Wait()
	if !ok {
		os.Stderr.Write(noise.Bytes())
		os.Exit(125)
	}
	os.Exit(code)
}

func check(err error) {
	if err != nil {
		log.Fatal(err)
	}
}

type accepted chan net.Conn

func (a accepted) Accept() (net.Conn, error) { return <-a, nil }
func (a accepted) Close() error              { return nil }
func (a accepted) Addr() net.Addr            { return &net.UnixAddr{Name: "link"} }

type asked struct {
	*wire.Conn
	dest string
}

type destKey struct{}

func (r *run) serve() (int, bool) {
	plain, secure := make(accepted, 64), make(accepted, 64)
	quiet := log.New(io.Discard, "", 0)
	ctx := func(ctx context.Context, c net.Conn) context.Context {
		if t, ok := c.(*tls.Conn); ok {
			c = t.NetConn()
		}
		return context.WithValue(ctx, destKey{}, c.(asked).dest)
	}
	go (&http.Server{Handler: http.HandlerFunc(r.forward("http")), ConnContext: ctx, ErrorLog: quiet}).Serve(plain)
	go (&http.Server{Handler: http.HandlerFunc(r.forward("https")), ConnContext: ctx, ErrorLog: quiet, TLSConfig: &tls.Config{GetCertificate: r.certificate}}).ServeTLS(secure, "", "")
	for {
		f, err := r.link.Recv()
		if err != nil {
			return 0, false
		}
		switch f.Kind {
		case wire.Stdout:
			os.Stdout.Write(f.Body)
		case wire.Stderr:
			os.Stderr.Write(f.Body)
		case wire.Exit:
			return int(f.ID), true
		case wire.Open:
			c := wire.NewConn(r.link, f.ID)
			r.mu.Lock()
			r.conns[f.ID] = c
			r.mu.Unlock()
			if d := string(f.Body); strings.HasSuffix(d, ":443") {
				secure <- asked{c, d}
			} else {
				plain <- asked{c, d}
			}
		case wire.Data, wire.Close:
			r.mu.Lock()
			c := r.conns[f.ID]
			if f.Kind == wire.Close {
				delete(r.conns, f.ID)
			}
			r.mu.Unlock()
			if c == nil {
				continue
			}
			if f.Kind == wire.Data {
				c.Feed(f.Body)
			} else {
				c.End()
			}
		}
	}
}

func (r *run) forward(scheme string) http.HandlerFunc {
	return func(w http.ResponseWriter, q *http.Request) {
		dest := q.Context().Value(destKey{}).(string)
		host, _, _ := net.SplitHostPort(dest)
		used := []string{}
		refuse := func(code int, why string) {
			r.record(map[string]any{"kind": "http", "decision": "deny", "dest": dest, "method": q.Method, "path": q.URL.Path, "reason": why})
			http.Error(w, "nautra: "+why, code)
		}
		if h := strings.ToLower(q.Host); h != host && h != dest {
			refuse(http.StatusMisdirectedRequest, "the request names another host than the connection")
			return
		}
		if !r.granted[dest] {
			refuse(http.StatusForbidden, dest+" was not granted")
			return
		}
		h := q.Header.Clone()
		for _, s := range r.secrets {
			for k, vs := range h {
				for i, v := range vs {
					if !strings.Contains(v, s.placeholder) {
						continue
					}
					if s.host != host || scheme != "https" {
						refuse(http.StatusForbidden, "secret "+s.name+" is not bound to this destination")
						return
					}
					h[k][i] = strings.ReplaceAll(v, s.placeholder, s.value)
					used = append(used, s.name)
				}
			}
		}
		for _, k := range []string{"Connection", "Proxy-Connection", "Keep-Alive", "Te", "Trailer", "Transfer-Encoding", "Upgrade"} {
			h.Del(k)
		}
		h.Set("Accept-Encoding", "identity")
		u := *q.URL
		u.Scheme, u.Host = scheme, dest
		n := (&http.Request{Method: q.Method, URL: &url.URL{Scheme: scheme, Host: dest, Path: u.Path, RawPath: u.RawPath, RawQuery: u.RawQuery}, Host: host, Header: h, Body: q.Body, ContentLength: q.ContentLength}).WithContext(q.Context())
		a, err := r.out.RoundTrip(n)
		if err != nil {
			refuse(http.StatusBadGateway, "the request failed: "+r.scrubbed(err.Error()))
			return
		}
		defer a.Body.Close()
		r.record(map[string]any{"kind": "http", "decision": "allow", "dest": dest, "method": q.Method, "path": q.URL.Path, "status": a.StatusCode, "secrets": used, "guest": q.Proto})
		for k, vs := range a.Header {
			if k == "Content-Length" || k == "Connection" || k == "Transfer-Encoding" {
				continue
			}
			for _, v := range vs {
				w.Header().Add(k, r.scrubbed(v))
			}
		}
		w.WriteHeader(a.StatusCode)
		r.scrub(w, a.Body)
	}
}

func (r *run) scrubbed(s string) string {
	for _, x := range r.secrets {
		s = strings.ReplaceAll(s, x.value, x.placeholder)
	}
	return s
}

func (r *run) scrub(w http.ResponseWriter, body io.Reader) {
	var held []byte
	b := make([]byte, 32<<10)
	for {
		n, err := body.Read(b)
		held = append(held, b[:n]...)
		keep := 0
		for _, s := range r.secrets {
			held = bytes.ReplaceAll(held, []byte(s.value), []byte(s.placeholder))
			for k := min(len(s.value)-1, len(held)); k > keep; k-- {
				if bytes.HasSuffix(held, []byte(s.value[:k])) {
					keep = k
				}
			}
		}
		if err != nil {
			keep = 0
		}
		w.Write(held[:len(held)-keep])
		held = append([]byte{}, held[len(held)-keep:]...)
		if err != nil {
			return
		}
		w.(http.Flusher).Flush()
	}
}

func (r *run) dial(ctx context.Context, network, dest string) (net.Conn, error) {
	var d net.Dialer
	if a := r.resolve[dest]; a != "" {
		return d.DialContext(ctx, network, a)
	}
	host, port, err := net.SplitHostPort(dest)
	if err != nil {
		return nil, err
	}
	ips, err := net.DefaultResolver.LookupNetIP(ctx, "ip4", host)
	if err != nil {
		return nil, err
	}
	for _, ip := range ips {
		if ip.IsGlobalUnicast() && !ip.IsPrivate() {
			return d.DialContext(ctx, network, net.JoinHostPort(ip.String(), port))
		}
	}
	return nil, fmt.Errorf("%s leads to no public address", host)
}

func (r *run) record(m map[string]any) {
	m["time"] = time.Now().UTC().Format(time.RFC3339)
	b, _ := json.Marshal(m)
	r.mu.Lock()
	defer r.mu.Unlock()
	fmt.Fprintf(r.audit, "%s\n", b)
}

func (r *run) authority() {
	k, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	check(err)
	t := &x509.Certificate{SerialNumber: serial(), Subject: pkix.Name{CommonName: "nautra, this run only"}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(24 * time.Hour), IsCA: true, BasicConstraintsValid: true, KeyUsage: x509.KeyUsageCertSign}
	der, err := x509.CreateCertificate(rand.Reader, t, t, &k.PublicKey, k)
	check(err)
	r.key = k
	r.ca, err = x509.ParseCertificate(der)
	check(err)
}

func serial() *big.Int {
	n, err := rand.Int(rand.Reader, new(big.Int).Lsh(big.NewInt(1), 127))
	check(err)
	return n
}

func (r *run) certificate(h *tls.ClientHelloInfo) (*tls.Certificate, error) {
	name, _, _ := net.SplitHostPort(h.Conn.(asked).dest)
	if s := strings.ToLower(h.ServerName); s != "" && s != name {
		return nil, fmt.Errorf("the handshake names another host")
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	if c := r.certs[name]; c != nil {
		return c, nil
	}
	k, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return nil, err
	}
	t := &x509.Certificate{SerialNumber: serial(), Subject: pkix.Name{CommonName: "nautra"}, DNSNames: []string{name}, NotBefore: time.Now().Add(-time.Hour), NotAfter: r.ca.NotAfter, KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth}}
	der, err := x509.CreateCertificate(rand.Reader, t, r.ca, &k.PublicKey, r.key)
	if err != nil {
		return nil, err
	}
	c := &tls.Certificate{Certificate: [][]byte{der}, PrivateKey: k}
	r.certs[name] = c
	return c, nil
}
