package main

// Timffle: one helper process serving many TCP connections (the `mux`
// capability of protocol 2). The extension learns from the hello reply that
// this helper can multiplex; from then on every frame it sends for a
// connection carries a `sid` (a positive integer of its choosing, never reused
// while that connection lives), and every reply for that connection carries
// the same `sid`. A frame without `sid` after hello selects the former
// one-connection-per-process behaviour instead (older extensions, the probe,
// extra capabilities): the first frame after hello decides, for the whole
// process.
//
// Each connection is served by the unchanged per-connection loop (serve) over
// an in-memory pipe, so flow control, timeouts, cancellation and the error
// sequence per connection are exactly the single-connection ones. This file
// only routes: frames in by sid, frames out tagged with their sid through one
// serialized stdout writer, and the process's own lifetime (it exits when it
// has been without connections for idleExit).

import (
	"bufio"
	"context"
	"encoding/binary"
	"encoding/json"
	"errors"
	"io"
	"strconv"
	"sync"
	"time"
)

const (
	// The capability name in the hello reply.
	muxCap = "mux"
	// Connections one process serves at most; the extension's own global limit.
	maxMuxSessions = 16
	// How long a process without connections waits for the next open before
	// it exits (the extension starts a new one when it needs it).
	defaultIdleExit = 30 * time.Second
	// A sid is a JavaScript safe integer; anything larger is a protocol error.
	maxSid = 1<<53 - 1
)

// bufferedInput is stdin behind the buffer the frame reader uses, with the
// file to close for the shutdown contract. The mux layer reads the first
// frames itself and then hands the same buffer to the per-connection loop, so
// nothing buffered is lost.
type bufferedInput struct {
	*bufio.Reader
	closer io.Closer
}

func (b bufferedInput) Close() error {
	if b.closer != nil {
		return b.closer.Close()
	}
	return nil
}

// replayInput serves one already-read frame before the rest of the input.
type replayInput struct {
	first []byte
	rest  bufferedInput
}

func (r *replayInput) Read(p []byte) (int, error) {
	if len(r.first) > 0 {
		n := copy(p, r.first)
		r.first = r.first[n:]
		return n, nil
	}
	return r.rest.Read(p)
}

func (r *replayInput) Close() error { return r.rest.Close() }

// muxFrame is a frame as the router sees it: only the fields it routes on.
type muxFrame struct {
	Sid  *int64 `json:"sid"`
	Type string `json:"type"`
}

// rawFrameReader returns whole frames (body only) from a buffered input.
func readRawFrame(r *bufio.Reader) ([]byte, error) {
	var header [4]byte
	if _, err := io.ReadFull(r, header[:]); err != nil {
		if errors.Is(err, io.EOF) {
			return nil, io.EOF
		}
		return nil, errInvalidFrame
	}
	n := binary.LittleEndian.Uint32(header[:])
	if n == 0 || n > maxInbound {
		return nil, errInvalidFrame
	}
	body := make([]byte, n)
	if _, err := io.ReadFull(r, body); err != nil {
		return nil, errInvalidFrame
	}
	return body, nil
}

// muxOutput is the one writer of stdout. A connection's frames arrive whole
// (outputLoop writes a frame in one call) and leave tagged with the sid.
type muxOutput struct {
	mu  sync.Mutex
	out io.Writer
	err error
}

// Write lets the router's own frames go through the same lock.
func (o *muxOutput) Write(p []byte) (int, error) {
	if err := o.write(p); err != nil {
		return 0, err
	}
	return len(p), nil
}

func (o *muxOutput) write(frame []byte) error {
	o.mu.Lock()
	defer o.mu.Unlock()
	if o.err != nil {
		return o.err
	}
	o.err = writeAll(o.out, frame)
	return o.err
}

// tagFrame builds the native message `{"sid":N,...rest of body}` with its
// length header. Every frame the connection loop emits is a JSON object.
func tagFrame(sid int64, body []byte) ([]byte, bool) {
	if len(body) == 0 || body[0] != '{' {
		return nil, false
	}
	var num [20]byte
	s := strconv.AppendInt(num[:0], sid, 10)
	const prefix = `{"sid":`
	n := len(prefix) + len(s) + 1 + len(body) - 1
	frame := make([]byte, 4, 4+n)
	binary.LittleEndian.PutUint32(frame, uint32(n))
	frame = append(frame, prefix...)
	frame = append(frame, s...)
	frame = append(frame, ',')
	frame = append(frame, body[1:]...)
	return frame, true
}

// sidWriter is a connection loop's stdout: it reassembles the frames the loop
// writes (whole frames in practice; short writes are handled all the same)
// and forwards each tagged with the sid.
type sidWriter struct {
	sid int64
	out *muxOutput
	buf []byte
}

func (w *sidWriter) Write(p []byte) (int, error) {
	w.buf = append(w.buf, p...)
	for len(w.buf) >= 4 {
		n := int(binary.LittleEndian.Uint32(w.buf))
		if len(w.buf) < 4+n {
			break
		}
		frame, ok := tagFrame(w.sid, w.buf[4:4+n])
		if !ok {
			return 0, errInvalidFrame
		}
		if err := w.out.write(frame); err != nil {
			return 0, err
		}
		w.buf = w.buf[4+n:]
	}
	if len(w.buf) == 0 {
		w.buf = nil
	}
	return len(p), nil
}

// muxSession is one connection: the pipe its frames are written to, and the
// signal that its loop has returned.
type muxSession struct {
	in   *io.PipeWriter
	done chan struct{}
}

func encodeTagged(sid int64, value any) ([]byte, error) {
	b, err := json.Marshal(value)
	if err != nil {
		return nil, err
	}
	frame, ok := tagFrame(sid, b)
	if !ok {
		return nil, errInvalidFrame
	}
	return frame, nil
}

// serveMux is the process entry point: hello, then either the multiplexed
// router or the single-connection loop, decided by the first frame after
// hello. Both own stdio and close it on return.
func serveMux(in io.Reader, out io.Writer, opt options) error {
	opt = opt.defaults()
	input := bufferedInput{Reader: bufio.NewReaderSize(in, inputBufferSize)}
	if c, ok := in.(io.Closer); ok {
		input.closer = c
	}
	closeAll := func() {
		_ = input.Close()
		if c, ok := out.(io.Closer); ok {
			_ = c.Close()
		}
	}
	// hello first, exactly as the single-connection loop requires it.
	body, err := readRawFrame(input.Reader)
	if err != nil {
		defer closeAll()
		if errors.Is(err, io.EOF) {
			return nil
		}
		return writeTerminal(out, "invalid", err)
	}
	var first muxFrame
	if json.Unmarshal(body, &first) != nil || first.Type != "hello" {
		defer closeAll()
		return writeTerminal(out, "invalid", errInvalidFrame)
	}
	caps := append(extraCaps(), muxCap)
	frame, err := encodeFrame(helloReply{Type: "hello", Version: version, Protocol: protocolVersion, Caps: caps})
	if err == nil {
		err = writeAll(out, frame)
	}
	if err != nil {
		closeAll()
		return err
	}
	// The next frame decides the mode.
	body, err = readRawFrame(input.Reader)
	if err != nil {
		defer closeAll()
		if errors.Is(err, io.EOF) {
			return nil
		}
		return writeTerminal(out, "invalid", err)
	}
	var second muxFrame
	if json.Unmarshal(body, &second) != nil {
		defer closeAll()
		return writeTerminal(out, "invalid", errInvalidFrame)
	}
	if second.Sid == nil {
		// One connection per process, the former behaviour. The greeting has
		// been answered; the loop takes over with the frame it has not seen.
		frame := make([]byte, 4+len(body))
		binary.LittleEndian.PutUint32(frame, uint32(len(body)))
		copy(frame[4:], body)
		opt.greeted = true
		return serve(&replayInput{first: frame, rest: input}, out, opt)
	}
	return runMux(input, out, opt, body, second)
}

// writeTerminal is the router's own error + closed, untagged: the process is
// ending for all connections (a frame that fits no connection).
func writeTerminal(out io.Writer, code string, cause error) error {
	for _, v := range []any{errorMessage(code), typeMessage{Type: "closed"}} {
		frame, err := encodeFrame(v)
		if err != nil {
			return err
		}
		if err := writeAll(out, frame); err != nil {
			return err
		}
	}
	return cause
}

// runMux routes frames to connection loops until stdin ends, a frame fits no
// connection, or the process has had no connection for idleExit.
func runMux(input bufferedInput, out io.Writer, opt options, body []byte, first muxFrame) error {
	output := &muxOutput{out: out}
	ctx, cancel := context.WithCancel(context.Background())
	var (
		mu       sync.Mutex
		sessions = make(map[int64]*muxSession)
		wg       sync.WaitGroup
	)
	// The loops' ends are reported here, so idleness is decided in this goroutine.
	ended := make(chan int64, maxMuxSessions)
	idle := newStoppedTimer()
	idleExit := opt.idleExit
	if idleExit <= 0 {
		idleExit = defaultIdleExit
	}
	defer func() {
		cancel()
		idle.Stop()
		_ = input.Close()
		// Ending a loop's input ends the loop (EOF is a silent end: Chrome is
		// gone or this process is), which closes its socket.
		mu.Lock()
		for _, s := range sessions {
			_ = s.in.Close()
		}
		mu.Unlock()
		wg.Wait()
		if c, ok := out.(io.Closer); ok {
			_ = c.Close()
		}
	}()

	type inFrame struct {
		body []byte
		hdr  muxFrame
		err  error
	}
	frames := make(chan inFrame)
	permit := make(chan struct{}, 1)
	go func() {
		for {
			select {
			case <-permit:
			case <-ctx.Done():
				return
			}
			b, err := readRawFrame(input.Reader)
			f := inFrame{body: b, err: err}
			if err == nil && json.Unmarshal(b, &f.hdr) != nil {
				f.err = errInvalidFrame
			}
			select {
			case frames <- f:
			case <-ctx.Done():
				return
			}
		}
	}()

	emitOwn := func(sid int64, code string) error {
		for _, v := range []any{errorMessage(code), typeMessage{Type: "closed"}} {
			frame, err := encodeTagged(sid, v)
			if err != nil {
				return err
			}
			if err := output.write(frame); err != nil {
				return err
			}
		}
		return nil
	}
	open := func(sid int64, body []byte) error {
		mu.Lock()
		_, exists := sessions[sid]
		full := len(sessions) >= maxMuxSessions
		mu.Unlock()
		if exists {
			// The loop will answer the duplicate open as the protocol error it is.
			return deliver(sessions, &mu, sid, body)
		}
		if full {
			return emitOwn(sid, "socket_limit")
		}
		idle.Stop()
		inR, inW := io.Pipe()
		s := &muxSession{in: inW, done: make(chan struct{})}
		mu.Lock()
		sessions[sid] = s
		mu.Unlock()
		sessionOpt := opt
		sessionOpt.greeted = true
		wg.Add(1)
		go func() {
			defer wg.Done()
			defer close(s.done)
			defer func() {
				if recover() != nil {
					// One connection's failure must not take the others: end
					// this one as an invalid state, keep serving the rest.
					_ = emitOwn(sid, "invalid")
				}
				_ = inR.Close()
				ended <- sid
			}()
			_ = serve(inR, &sidWriter{sid: sid, out: output}, sessionOpt)
		}()
		return deliver(sessions, &mu, sid, body)
	}

	// The frame after hello has been read already.
	pending := &inFrame{body: body, hdr: first}
	permitOut := false
	for {
		var f inFrame
		if pending != nil {
			f, pending = *pending, nil
		} else {
			if !permitOut {
				permit <- struct{}{}
				permitOut = true
			}
			select {
			case f = <-frames:
				permitOut = false
			case sid := <-ended:
				mu.Lock()
				delete(sessions, sid)
				none := len(sessions) == 0
				mu.Unlock()
				if none {
					idle.Reset(idleExit)
				}
				continue
			case <-idle.C:
				mu.Lock()
				none := len(sessions) == 0
				mu.Unlock()
				if none {
					return nil
				}
				continue
			}
		}
		if f.err != nil {
			if errors.Is(f.err, io.EOF) {
				return nil
			}
			return writeTerminal(output, "invalid", f.err)
		}
		if f.hdr.Sid == nil || *f.hdr.Sid <= 0 || *f.hdr.Sid > maxSid || f.hdr.Type == "hello" {
			return writeTerminal(output, "invalid", errInvalidFrame)
		}
		sid := *f.hdr.Sid
		if f.hdr.Type == "open" {
			if err := open(sid, f.body); err != nil {
				return err
			}
			continue
		}
		// Frames for a connection that has ended already (an ack that crossed
		// the loop's closed) have no one to go to; the single-connection
		// process would be gone by then too.
		if err := deliver(sessions, &mu, sid, f.body); err != nil {
			return err
		}
	}
}

// deliver writes a frame into the connection's pipe. A connection that is
// gone (its loop returned, so the pipe is closed) drops the frame silently.
func deliver(sessions map[int64]*muxSession, mu *sync.Mutex, sid int64, body []byte) error {
	mu.Lock()
	s := sessions[sid]
	mu.Unlock()
	if s == nil {
		return nil
	}
	frame := make([]byte, 4+len(body))
	binary.LittleEndian.PutUint32(frame, uint32(len(body)))
	copy(frame[4:], body)
	_, _ = s.in.Write(frame)
	return nil
}
