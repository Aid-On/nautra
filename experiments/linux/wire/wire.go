// SPDX-License-Identifier: Apache-2.0
package wire

import (
	"bufio"
	"encoding/binary"
	"fmt"
	"io"
	"net"
	"sync"
	"time"
)

const (
	Open   = 'O'
	Data   = 'D'
	Close  = 'C'
	Stdout = '1'
	Stderr = '2'
	Exit   = 'X'
	Config = 'G'
)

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
}

func New(r io.Reader, w io.Writer) *Link { return &Link{r: bufio.NewReader(r), w: w} }

func (l *Link) Send(kind byte, id uint32, body []byte) error {
	for {
		n := min(len(body), maxFrame)
		b := make([]byte, 9+n)
		b[0] = kind
		binary.BigEndian.PutUint32(b[1:], id)
		binary.BigEndian.PutUint32(b[5:], uint32(n))
		copy(b[9:], body[:n])
		l.mu.Lock()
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
	once sync.Once
}

func NewConn(l *Link, id uint32) *Conn {
	c := &Conn{link: l, id: id}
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
	defer c.mu.Unlock()
	for len(c.buf) == 0 && !c.eof {
		c.cond.Wait()
	}
	if len(c.buf) == 0 {
		return 0, io.EOF
	}
	n := copy(p, c.buf)
	c.buf = c.buf[n:]
	return n, nil
}

func (c *Conn) Write(p []byte) (int, error) {
	if len(p) == 0 {
		return 0, nil
	}
	return len(p), c.link.Send(Data, c.id, p)
}

func (c *Conn) Close() error {
	c.once.Do(func() { c.link.Send(Close, c.id, nil) })
	c.End()
	return nil
}

func (c *Conn) LocalAddr() net.Addr              { return &net.UnixAddr{Name: "link"} }
func (c *Conn) RemoteAddr() net.Addr             { return &net.UnixAddr{Name: "guest"} }
func (c *Conn) SetDeadline(time.Time) error      { return nil }
func (c *Conn) SetReadDeadline(time.Time) error  { return nil }
func (c *Conn) SetWriteDeadline(time.Time) error { return nil }
