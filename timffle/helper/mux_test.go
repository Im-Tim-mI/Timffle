package main

import (
	"context"
	"encoding/base64"
	"errors"
	"io"
	"net"
	"sync"
	"testing"
	"time"
)

// Timffle: tests of the multiplexed mode (mux.go). The per-connection
// behaviour is covered by bridge_test.go; these cover the routing, the
// isolation of one connection's failure, the process lifetime and the
// compatibility paths.

// peers hands out a fresh fake TCP peer per open, in dial order.
type peers struct {
	mu    sync.Mutex
	conns []net.Conn
	ready chan struct{}
}

func newPeers(t *testing.T) (*peers, options) {
	t.Helper()
	p := &peers{ready: make(chan struct{}, 64)}
	opt := options{allowPrivate: true, idleExit: 80 * time.Millisecond, dial: func(context.Context, string, string) (net.Conn, error) {
		a, b := net.Pipe()
		t.Cleanup(func() { a.Close(); b.Close() })
		p.mu.Lock()
		p.conns = append(p.conns, b)
		p.mu.Unlock()
		p.ready <- struct{}{}
		return a, nil
	}}
	return p, opt
}

// peer returns the i-th dialed connection's far end (0-based), once dialed.
func (p *peers) peer(t *testing.T, i int) net.Conn {
	t.Helper()
	for {
		p.mu.Lock()
		if i < len(p.conns) {
			c := p.conns[i]
			p.mu.Unlock()
			return c
		}
		p.mu.Unlock()
		select {
		case <-p.ready:
		case <-time.After(2 * time.Second):
			t.Fatalf("peer %d never dialed", i)
		}
	}
}

func startMux(t *testing.T, opt options) *client {
	t.Helper()
	return startHost(t, func(in io.Reader, out io.Writer) error { return serveMux(in, out, opt) })
}

// drained checks that nothing else came out before the host closed its output.
func (c *client) drained() {
	c.t.Helper()
	for m := range c.messages {
		c.t.Errorf("unexpected message after exit: %v", m)
	}
}

func (c *client) helloMux() {
	c.t.Helper()
	c.send(request{Type: "hello"})
	m := c.expect("hello")
	if m["version"] != version || m["protocol"] != float64(2) {
		c.t.Fatalf("bad hello: %v", m)
	}
	caps, _ := m["caps"].([]any)
	for _, v := range caps {
		if v == muxCap {
			return
		}
	}
	c.t.Fatalf("hello without %q cap: %v", muxCap, m)
}

type sidFrame map[string]any

func (c *client) sendSid(sid int, v sidFrame) {
	c.t.Helper()
	v["sid"] = sid
	c.send(v)
}

// expectSid reads one frame and checks its sid and type.
func (c *client) expectSid(sid int, typ string) map[string]any {
	c.t.Helper()
	m := c.recv()
	if m["sid"] != float64(sid) || m["type"] != typ {
		c.t.Fatalf("got %v, want sid %d %q", m, sid, typ)
	}
	return m
}

func (c *client) openSid(sid int) {
	c.t.Helper()
	c.sendSid(sid, sidFrame{"type": "open", "host": "127.0.0.1", "port": 1234})
	c.expectSid(sid, "opened")
}

func readN(t *testing.T, c net.Conn, n int) []byte {
	t.Helper()
	b := make([]byte, n)
	_ = c.SetReadDeadline(time.Now().Add(2 * time.Second))
	if _, err := io.ReadFull(c, b); err != nil {
		t.Fatalf("peer read: %v", err)
	}
	return b
}

func TestMuxHelloAdvertisesCapAndLegacyOpenStillWorks(t *testing.T) {
	p, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	// No sid: the single-connection loop, unchanged.
	c.send(request{Type: "open", Host: "127.0.0.1", Port: 1234})
	m := c.expect("opened")
	if _, tagged := m["sid"]; tagged {
		t.Fatalf("legacy reply carries a sid: %v", m)
	}
	c.send(request{Type: "send", Data: base64.StdEncoding.EncodeToString([]byte("hi"))})
	if string(readN(t, p.peer(t, 0), 2)) != "hi" {
		t.Fatal("payload differs")
	}
	c.expect("sent")
	c.send(request{Type: "close"})
	c.terminal("")
}

func TestMuxHelloOnlyThenEOF(t *testing.T) {
	_, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	_ = c.in.Close()
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
	c.drained()
}

func TestMuxRequiresHelloFirst(t *testing.T) {
	_, opt := newPeers(t)
	c := startMux(t, opt)
	c.sendSid(1, sidFrame{"type": "open", "host": "127.0.0.1", "port": 1})
	c.terminal("invalid")
}

func TestMuxTwoConnectionsInterleave(t *testing.T) {
	p, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	c.openSid(1)
	c.openSid(2)
	one, two := p.peer(t, 0), p.peer(t, 1)
	// Sends on both before either is acknowledged: each has its own slot.
	c.sendSid(1, sidFrame{"type": "send", "data": base64.StdEncoding.EncodeToString([]byte("to-one"))})
	c.sendSid(2, sidFrame{"type": "send", "data": base64.StdEncoding.EncodeToString([]byte("to-two"))})
	if string(readN(t, one, 6)) != "to-one" || string(readN(t, two, 6)) != "to-two" {
		t.Fatal("payload differs")
	}
	got := map[float64]bool{}
	for range 2 {
		m := c.expect("sent")
		got[m["sid"].(float64)] = true
	}
	if !got[1] || !got[2] {
		t.Fatalf("sent for %v", got)
	}
	// Data from both peers; the acks are per connection.
	go func() { _ = writeAll(two, []byte("from-two")) }()
	m := c.expectSid(2, "data")
	if b, _ := base64.StdEncoding.DecodeString(m["data"].(string)); string(b) != "from-two" {
		t.Fatalf("data %v", m)
	}
	go func() { _ = writeAll(one, []byte("from-one")) }()
	m = c.expectSid(1, "data")
	if b, _ := base64.StdEncoding.DecodeString(m["data"].(string)); string(b) != "from-one" {
		t.Fatalf("data %v", m)
	}
	// Ack only connection 2: it may read again, connection 1 waits.
	c.sendSid(2, sidFrame{"type": "ack"})
	go func() { _ = writeAll(two, []byte("more")) }()
	c.expectSid(2, "data")
	c.sendSid(2, sidFrame{"type": "ack"})
	c.sendSid(1, sidFrame{"type": "ack"})
	// Closing one connection leaves the other open.
	c.sendSid(1, sidFrame{"type": "close"})
	c.expectSid(1, "closed")
	_ = one.SetReadDeadline(time.Now().Add(2 * time.Second))
	if _, err := one.Read(make([]byte, 1)); err == nil {
		t.Fatal("closed connection's socket still open")
	}
	c.sendSid(2, sidFrame{"type": "send", "data": base64.StdEncoding.EncodeToString([]byte("still"))})
	if string(readN(t, two, 5)) != "still" {
		t.Fatal("payload differs")
	}
	c.expectSid(2, "sent")
	// Remote close of the last connection, then the idle exit.
	_ = two.Close()
	c.expectSid(2, "closed")
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
	c.drained()
}

func TestMuxIdleExitWaitsForNextOpen(t *testing.T) {
	p, opt := newPeers(t)
	opt.idleExit = 300 * time.Millisecond
	c := startMux(t, opt)
	c.helloMux()
	c.openSid(1)
	c.sendSid(1, sidFrame{"type": "close"})
	c.expectSid(1, "closed")
	time.Sleep(100 * time.Millisecond)
	// A new connection within the idle period cancels the exit.
	c.openSid(2)
	time.Sleep(400 * time.Millisecond)
	select {
	case <-c.done:
		t.Fatal("exited with a connection open")
	default:
	}
	c.sendSid(2, sidFrame{"type": "send", "data": base64.StdEncoding.EncodeToString([]byte("x"))})
	readN(t, p.peer(t, 1), 1)
	c.expectSid(2, "sent")
	c.sendSid(2, sidFrame{"type": "close"})
	c.expectSid(2, "closed")
	start := time.Now()
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
	if d := time.Since(start); d < 200*time.Millisecond {
		t.Fatalf("exited after %v, before the idle period", d)
	}
}

func TestMuxOneConnectionsFailureIsIsolated(t *testing.T) {
	p, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	c.openSid(1)
	c.openSid(2)
	// A second send while one is in flight is a flow-control violation of
	// connection 1 only. The peer does not read, so the first send blocks.
	data := base64.StdEncoding.EncodeToString([]byte("a"))
	c.sendSid(1, sidFrame{"type": "send", "data": data})
	c.sendSid(1, sidFrame{"type": "send", "data": data})
	c.expectSid(1, "error")
	c.expectSid(1, "closed")
	c.sendSid(2, sidFrame{"type": "send", "data": data})
	readN(t, p.peer(t, 1), 1)
	c.expectSid(2, "sent")
	// Frames for the ended connection are dropped, not fatal.
	c.sendSid(1, sidFrame{"type": "ack"})
	c.sendSid(7, sidFrame{"type": "ack"})
	c.noMessage()
	c.sendSid(2, sidFrame{"type": "close"})
	c.expectSid(2, "closed")
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
}

func TestMuxDuplicateOpenEndsThatConnectionOnly(t *testing.T) {
	_, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	c.openSid(1)
	c.openSid(2)
	c.sendSid(1, sidFrame{"type": "open", "host": "127.0.0.1", "port": 1})
	c.expectSid(1, "error")
	c.expectSid(1, "closed")
	c.sendSid(2, sidFrame{"type": "close"})
	c.expectSid(2, "closed")
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
}

func TestMuxConnectionLimit(t *testing.T) {
	_, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	for sid := 1; sid <= maxMuxSessions; sid++ {
		c.openSid(sid)
	}
	c.sendSid(maxMuxSessions+1, sidFrame{"type": "open", "host": "127.0.0.1", "port": 1})
	if m := c.expectSid(maxMuxSessions+1, "error"); m["code"] != "socket_limit" {
		t.Fatalf("got %v", m)
	}
	c.expectSid(maxMuxSessions+1, "closed")
	// The existing ones are untouched.
	c.sendSid(3, sidFrame{"type": "close"})
	c.expectSid(3, "closed")
	// A slot is free again once the router has seen the end.
	time.Sleep(20 * time.Millisecond)
	c.openSid(maxMuxSessions + 2)
}

func TestMuxFrameWithoutSidIsFatal(t *testing.T) {
	for _, bad := range []any{
		request{Type: "ack"},
		sidFrame{"type": "ack", "sid": 0},
		sidFrame{"type": "ack", "sid": -3},
		sidFrame{"type": "ack", "sid": "1"},
		sidFrame{"type": "hello", "sid": 5},
	} {
		p, opt := newPeers(t)
		c := startMux(t, opt)
		c.helloMux()
		c.openSid(1)
		c.send(bad)
		m := c.expect("error")
		if _, tagged := m["sid"]; tagged || m["code"] != "invalid" {
			t.Fatalf("got %v", m)
		}
		c.expect("closed")
		if err := c.wait(); !errors.Is(err, errInvalidFrame) {
			t.Fatalf("exit error %v", err)
		}
		_ = p.peer(t, 0).SetReadDeadline(time.Now().Add(2 * time.Second))
		if _, err := p.peer(t, 0).Read(make([]byte, 1)); err == nil {
			t.Fatal("socket of the open connection survived the fatal frame")
		}
	}
}

func TestMuxEOFClosesEveryConnection(t *testing.T) {
	p, opt := newPeers(t)
	c := startMux(t, opt)
	c.helloMux()
	c.openSid(1)
	c.openSid(2)
	_ = c.in.Close()
	if err := c.wait(); err != nil {
		t.Fatal(err)
	}
	for i := range 2 {
		_ = p.peer(t, i).SetReadDeadline(time.Now().Add(2 * time.Second))
		if _, err := p.peer(t, i).Read(make([]byte, 1)); err == nil {
			t.Fatalf("socket %d survived EOF", i)
		}
	}
	c.drained()
}

func TestTagFrame(t *testing.T) {
	frame, ok := tagFrame(42, []byte(`{"type":"sent"}`))
	if !ok || string(frame[4:]) != `{"sid":42,"type":"sent"}` || int(frame[0]) != len(frame)-4 {
		t.Fatalf("tagged %q", frame)
	}
	if _, ok := tagFrame(1, []byte(`[]`)); ok {
		t.Fatal("tagged a non-object")
	}
	// Short writes into the tagged writer reassemble into whole frames.
	out := &muxOutput{out: io.Discard}
	w := &sidWriter{sid: 1, out: out}
	for _, b := range frame {
		if _, err := w.Write([]byte{b}); err != nil {
			t.Fatal(err)
		}
	}
	if w.buf != nil {
		t.Fatalf("leftover %q", w.buf)
	}
}
