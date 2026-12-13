package main

import (
	"bufio"
	"bytes"
	"context"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"errors"
	"io"
	"net"
	"sync"
	"sync/atomic"
	"time"
)

const (
	protocolVersion     = 2
	maxInbound          = 1 << 20
	maxSend             = 64 << 10
	readChunk           = 32 << 10
	defaultTimeout      = 20 * time.Second
	minTimeout          = time.Second
	maxTimeout          = 120 * time.Second
	defaultStallTimeout = 30 * time.Second
	maxRequestBacklog   = 8
)

var (
	errInvalidFrame  = errors.New("invalid native message")
	errFlowControl   = errors.New("native flow control violation")
	errOutputTimeout = errors.New("native output stalled")
)

type request struct {
	Type      string `json:"type"`
	Host      string `json:"host"`
	Port      int    `json:"port"`
	TimeoutMs int64  `json:"timeoutMs"`
	Data      string `json:"data"`
	// open only. A pointer, so that a present but empty value fails instead of
	// reading as absent.
	LanHost *string `json:"lanHost,omitempty"`
	// Timffle: the frame as received, for commands handled outside this file
	// (extra.go); never serialized.
	raw json.RawMessage
}

type options struct {
	// Internal tests only. The production entry point cannot enable this.
	allowPrivate bool
	lookup       func(context.Context, string) ([]net.IPAddr, error)
	dial         func(context.Context, string, string) (net.Conn, error)
	// Shorter limits allow deterministic tests without real network traffic.
	writeTimeout  time.Duration
	ackTimeout    time.Duration
	outputTimeout time.Duration
	// Timffle: the hello has been answered by the caller (mux.go), so the loop
	// starts past it and must not see another.
	greeted bool
	// Timffle: how long a multiplexing process without connections lives
	// (mux.go); zero means the default.
	idleExit time.Duration
}

func (o options) defaults() options {
	if o.lookup == nil {
		o.lookup = net.DefaultResolver.LookupIPAddr
	}
	if o.dial == nil {
		o.dial = (&net.Dialer{}).DialContext
	}
	if o.writeTimeout <= 0 {
		o.writeTimeout = defaultStallTimeout
	}
	if o.ackTimeout <= 0 {
		o.ackTimeout = defaultStallTimeout
	}
	if o.outputTimeout <= 0 {
		o.outputTimeout = defaultStallTimeout
	}
	return o
}

// wireRequest is the frame as parsed. `data` stays the JSON text (the quoted
// base64) so that a send's payload is decoded straight from the frame body
// instead of through an intermediate string.
type wireRequest struct {
	Type      string          `json:"type"`
	Host      string          `json:"host"`
	Port      int             `json:"port"`
	TimeoutMs int64           `json:"timeoutMs"`
	Data      json.RawMessage `json:"data"`
	LanHost   *string         `json:"lanHost,omitempty"`
}

// Timffle: frameReader reads the session's frames into one body buffer (the
// inbound limit bounds it) and decodes send payloads into one data buffer.
// Both are reused: the body is only looked at until the next read (frames an
// extra capability keeps are copied), and the protocol allows one send in
// flight, so the previous payload has been written before the next one is
// decoded (the caller claims the send slot before calling decodeSend).
type frameReader struct {
	r    io.Reader
	body []byte
	wire wireRequest
	data []byte
}

// The buffer makes header and body one read for frames up to its size (game
// packets are far smaller; a larger body is read straight into the body
// buffer). It is kept modest: a process that only answers hello pays for it too.
const inputBufferSize = 16 << 10

func newFrameReader(r io.Reader) *frameReader {
	return &frameReader{r: bufio.NewReaderSize(r, inputBufferSize)}
}

// read returns the next frame. The returned request's Data is empty for a
// send; its payload is still in the frame and is decoded by decodeSend.
func (f *frameReader) read() (request, error) {
	var header [4]byte
	if _, err := io.ReadFull(f.r, header[:]); err != nil {
		if errors.Is(err, io.EOF) {
			return request{}, io.EOF
		}
		return request{}, errInvalidFrame
	}
	n := binary.LittleEndian.Uint32(header[:])
	if n == 0 || n > maxInbound {
		return request{}, errInvalidFrame
	}
	if cap(f.body) < int(n) {
		f.body = make([]byte, n)
	}
	body := f.body[:n]
	if _, err := io.ReadFull(f.r, body); err != nil {
		return request{}, errInvalidFrame
	}
	// Unmarshal keeps fields the frame does not mention, so the struct is
	// reset; the raw payload's capacity is kept so that it is not reallocated.
	f.wire = wireRequest{Data: f.wire.Data[:0]}
	if err := json.Unmarshal(body, &f.wire); err != nil || f.wire.Type == "" {
		return request{}, errInvalidFrame
	}
	w := &f.wire
	if string(w.Data) == "null" || string(w.Data) == `""` {
		// Absent, null and empty all read as the empty string before.
		w.Data = w.Data[:0]
	}
	req := request{Type: w.Type, Host: w.Host, Port: w.Port, TimeoutMs: w.TimeoutMs, LanHost: w.LanHost}
	if extraHandles(req.Type) {
		// These frames outlive the next read.
		req.raw = append(json.RawMessage(nil), body...)
		if len(w.Data) != 0 {
			if err := json.Unmarshal(w.Data, &req.Data); err != nil {
				return request{}, errInvalidFrame
			}
		}
	}
	return req, nil
}

// hasData reports whether the last frame carried a data field.
func (f *frameReader) hasData() bool { return len(f.wire.Data) != 0 }

// decodeSend decodes the last frame's send payload into the shared data
// buffer; see decodeSendData for what is accepted.
func (f *frameReader) decodeSend() ([]byte, bool) {
	raw := f.wire.Data
	if len(raw) == 0 {
		return nil, true
	}
	if len(raw) < 2 || raw[0] != '"' || raw[len(raw)-1] != '"' {
		// Not a JSON string: Unmarshal into a string field failed before.
		return nil, false
	}
	inner := raw[1 : len(raw)-1]
	if bytes.IndexByte(inner, '\\') >= 0 {
		// Escapes never come from the extension (base64 needs none); decode
		// the string the general way rather than reproduce JSON's escaping.
		var s string
		if err := json.Unmarshal(raw, &s); err != nil {
			return nil, false
		}
		return decodeSendData(s)
	}
	if f.data == nil {
		// The longest encoding allowed in can decode to two bytes over maxSend
		// (then rejected); Decode needs room for them.
		f.data = make([]byte, base64.StdEncoding.DecodedLen(base64.StdEncoding.EncodedLen(maxSend)))
	}
	return decodeSendBytes(inner, f.data)
}

// readFrame reads one frame from a fresh reader (tests and the former entry
// point); a send's payload is returned decoded into Data's place as before.
func readFrame(r io.Reader) (request, error) {
	f := newFrameReader(r)
	req, err := f.read()
	if err != nil {
		return req, err
	}
	if f.hasData() {
		if err := json.Unmarshal(f.wire.Data, &req.Data); err != nil {
			return request{}, errInvalidFrame
		}
	}
	return req, nil
}

// The helper's replies. Field names and values are the protocol's; only the
// key order inside a frame differs from the former map encoding.
type typeMessage struct {
	Type string `json:"type"`
}
type errorReply struct {
	Type string `json:"type"`
	Code string `json:"code"`
}
type helloReply struct {
	Type     string `json:"type"`
	Version  string `json:"version"`
	Protocol int    `json:"protocol"`
	// Timffle: what this build can do beyond the socket bridge (extra.go);
	// absent in the plain build. Extensions that do not know a capability
	// ignore it, so the protocol number stays.
	Caps []string `json:"caps,omitempty"`
}

// dataReply carries the raw bytes; encodeFrame base64-encodes them straight
// into the frame.
type dataReply struct {
	Data []byte
}

func errorMessage(code string) errorReply { return errorReply{Type: "error", Code: code} }
func dataMessage(data []byte) dataReply   { return dataReply{Data: data} }

const (
	dataFramePrefix = `{"type":"data","data":"`
	dataFrameSuffix = `"}`
)

// encodeFrame serializes one native message with its 4-byte length header.
// A data frame is written in one allocation: the base64 alphabet contains
// nothing that JSON escapes, so the payload needs no further quoting.
func encodeFrame(value any) ([]byte, error) {
	if d, ok := value.(dataReply); ok {
		n := base64.StdEncoding.EncodedLen(len(d.Data))
		body := len(dataFramePrefix) + n + len(dataFrameSuffix)
		frame := make([]byte, 4+body)
		binary.LittleEndian.PutUint32(frame, uint32(body))
		p := frame[4:4]
		p = append(p, dataFramePrefix...)
		base64.StdEncoding.Encode(p[len(p):len(p)+n], d.Data)
		p = p[:len(p)+n]
		p = append(p, dataFrameSuffix...)
		return frame[:4+len(p)], nil
	}
	b, err := json.Marshal(value)
	if err != nil {
		return nil, err
	}
	frame := make([]byte, len(b)+4)
	binary.LittleEndian.PutUint32(frame, uint32(len(b)))
	copy(frame[4:], b)
	return frame, nil
}

// writeAll handles legal short writes, detects broken writers and never spins
// on a (0,nil) write. The caller supplies cancellation/deadline enforcement.
func writeAll(w io.Writer, b []byte) error {
	for len(b) > 0 {
		n, err := w.Write(b)
		if n < 0 || n > len(b) {
			return io.ErrShortWrite
		}
		b = b[n:]
		if err != nil {
			return err
		}
		if n == 0 {
			return io.ErrShortWrite
		}
	}
	return nil
}

type outputFrame struct {
	body []byte
	done chan error
}

// One writer, one bounded in-flight frame, no data queue. Even a blocked stdout
// cannot block cancellation or retain an unbounded number of goroutines.
// Real native stdio is owned by this session and closed during shutdown.
// A non-closable injected reader/writer must itself be nonblocking; Go cannot
// interrupt arbitrary third-party io.Reader/Writer implementations.
func outputLoop(out io.Writer, frames <-chan outputFrame, stop <-chan struct{}) {
	for {
		select {
		case <-stop:
			return
		case f := <-frames:
			err := writeAll(out, f.body)
			f.done <- err
			if err != nil {
				return
			}
		}
	}
}

// Timffle: a stopped timer that a session re-arms with Reset for each use
// (output, write and ack deadlines) instead of allocating one per message.
// go.mod is ≥ 1.23, so Stop/Reset never leave a stale tick in the channel.
func newStoppedTimer() *time.Timer {
	t := time.NewTimer(time.Hour)
	t.Stop()
	return t
}

func sendFrame(out chan<- outputFrame, value any, timeout time.Duration, abort <-chan struct{}, timer *time.Timer) error {
	frame, err := encodeFrame(value)
	if err != nil {
		return err
	}
	done := make(chan error, 1)
	timer.Reset(timeout)
	defer timer.Stop()
	select {
	case out <- outputFrame{frame, done}:
	case <-abort:
		return context.Canceled
	case <-timer.C:
		return errOutputTimeout
	}
	select {
	case err := <-done:
		return err
	case <-abort:
		return context.Canceled
	case <-timer.C:
		return errOutputTimeout
	}
}

type inputEvent struct {
	req  request
	data []byte
}
type inputEnd struct {
	err    error
	code   string
	silent bool
}

// The scanner never waits on the socket, DNS, or stdout. This is important:
// queued sends must not hide EOF/close behind a blocked TCP Write. There is one
// permitted send in flight and a small fixed-size control-message backlog.
// Violating that bound terminates the session rather than blocking the scanner.
func inputLoop(in io.Reader, requests chan<- inputEvent, ended chan<- inputEnd, abort chan<- struct{}, stop <-chan struct{}, sendBusy *atomic.Bool) {
	finish := func(e inputEnd) { ended <- e; close(abort) }
	frames := newFrameReader(in)
	for {
		req, err := frames.read()
		if err != nil {
			if errors.Is(err, io.EOF) {
				finish(inputEnd{silent: true})
			} else {
				finish(inputEnd{err: err, code: "invalid"})
			}
			return
		}
		if req.Type == "close" {
			finish(inputEnd{})
			return
		}
		extra := extraHandles(req.Type)
		switch req.Type {
		case "hello", "open", "send", "ack":
		default:
			if !extra {
				finish(inputEnd{err: errInvalidFrame, code: "invalid"})
				return
			}
		}
		if len(req.Host) > 255 || (req.Type != "open" && !extra && (req.Host != "" || req.Port != 0 || req.TimeoutMs != 0 || req.LanHost != nil)) || (req.Type != "send" && frames.hasData()) {
			finish(inputEnd{err: errInvalidFrame, code: "invalid"})
			return
		}
		event := inputEvent{req: req}
		if extra {
			// Timffle: an extra capability's commands may come at a steady rate
			// (media frames); its loop drains them, so wait rather than fail.
			select {
			case requests <- event:
				continue
			case <-stop:
				return
			}
		}
		if req.Type == "send" {
			// Claim the send slot first: once it is free, the previous payload
			// has been written, so the shared decode buffer may be reused.
			if !sendBusy.CompareAndSwap(false, true) {
				finish(inputEnd{err: errFlowControl, code: "invalid"})
				return
			}
			b, ok := frames.decodeSend()
			if !ok {
				finish(inputEnd{err: errInvalidFrame, code: "invalid"})
				return
			}
			event.data = b
		}
		select {
		case <-stop:
			return
		default:
		}
		select {
		case requests <- event:
		case <-stop:
			return
		default:
			finish(inputEnd{err: errFlowControl, code: "invalid"})
			return
		}
	}
}

// decodeSendData decodes a send's payload. Newlines and noncanonical
// encodings are rejected (browser btoa output is always canonical): the
// strict decoder refuses nonzero padding bits, and the only characters it
// would skip are CR and LF, so refusing those up front, plus the length
// check, leaves exactly the inputs whose re-encoding reproduces them.
func decodeSendData(data string) ([]byte, bool) {
	// Check the encoded size before allocating a decode buffer.
	if len(data) > base64.StdEncoding.EncodedLen(maxSend) {
		return nil, false
	}
	return decodeSendBytes([]byte(data), make([]byte, base64.StdEncoding.DecodedLen(len(data))))
}

// decodeSendBytes is decodeSendData over the encoded bytes, decoding into dst
// (at least maxSend bytes, or DecodedLen of the input).
func decodeSendBytes(data, dst []byte) ([]byte, bool) {
	if len(data) > base64.StdEncoding.EncodedLen(maxSend) || bytes.ContainsAny(data, "\r\n") {
		return nil, false
	}
	n, err := base64.StdEncoding.Strict().Decode(dst, data)
	if err != nil || n > maxSend || len(data) != base64.StdEncoding.EncodedLen(n) {
		return nil, false
	}
	return dst[:n], true
}

type connectResult struct {
	conn net.Conn
	code string
}
type readResult struct {
	data []byte
	err  error
}

// serve owns both stdio handles and the single TCP socket for this process
// (or, under mux.go, the pipe and tagged writer of one connection).
// All protocol-state mutations and output ordering are in this event loop.
func serve(in io.Reader, out io.Writer, opt options) error {
	opt = opt.defaults()
	ctx, cancel := context.WithCancel(context.Background())
	stopOutput := make(chan struct{})
	abort := make(chan struct{})
	ended := make(chan inputEnd, 1)
	requests := make(chan inputEvent, maxRequestBacklog)
	output := make(chan outputFrame)
	var sendBusy atomic.Bool
	var conn net.Conn
	var connectionWG sync.WaitGroup
	defer func() {
		cancel()
		if conn != nil {
			_ = conn.Close()
		}
		if c, ok := in.(io.Closer); ok {
			_ = c.Close()
		}
		close(stopOutput)
		if c, ok := out.(io.Closer); ok {
			_ = c.Close()
		}
		connectionWG.Wait()
	}()
	go inputLoop(in, requests, ended, abort, ctx.Done(), &sendBusy)
	go outputLoop(out, output, stopOutput)
	// Network cancellation must not depend on the event loop's stdout writer.
	go func() {
		select {
		case <-abort:
			cancel()
		case <-ctx.Done():
		}
	}()

	var ending *inputEnd
	var outputDead bool
	var errorSent, closedSent bool
	outputTimer := newStoppedTimer()
	emit := func(value any) error {
		interrupted := (<-chan struct{})(abort)
		if ending != nil {
			interrupted = nil
		}
		err := sendFrame(output, value, opt.outputTimeout, interrupted, outputTimer)
		if err != nil && !errors.Is(err, context.Canceled) {
			outputDead = true
		}
		return err
	}
	finish := func(code string, cause error) error {
		cancel()
		if conn != nil {
			_ = conn.Close()
		}
		// EOF means Chrome is gone: don't spend 30s trying to notify a dead peer.
		if outputDead || (ending != nil && ending.silent) {
			return cause
		}
		// Canceled means Chrome closed its end meanwhile (possibly right after
		// reading these frames): a normal end, not a reason to exit non-zero.
		if code != "" && !errorSent {
			errorSent = true
			if err := emit(errorMessage(code)); err != nil && !errors.Is(err, context.Canceled) {
				return err
			}
		}
		if !closedSent {
			closedSent = true
			if err := emit(typeMessage{Type: "closed"}); err != nil && !errors.Is(err, context.Canceled) {
				return err
			}
		}
		return cause
	}
	absorbEnd := func() bool {
		if ending != nil {
			return true
		}
		select {
		case e := <-ended:
			ending = &e
			return true
		default:
			return false
		}
	}

	connected := make(chan connectResult)
	reads := make(chan readResult, 1)
	writes := make(chan error, 1)
	var opening, writing bool
	greeted := opt.greeted
	// Timffle: the ack and write timers are created once the socket is open and
	// re-armed per chunk; a hello-only process never allocates them (N2).
	var ackTimer *time.Timer
	var ackDeadline <-chan time.Time
	var writeTimer *time.Timer
	var writeDeadline <-chan time.Time
	var waitingAck bool
	var afterAck error
	defer func() {
		if ackTimer != nil {
			ackTimer.Stop()
		}
		if writeTimer != nil {
			writeTimer.Stop()
		}
	}()
	// One read is in flight at a time, and the next is only permitted (after
	// opened, or after an ack) once the previous chunk has been encoded into
	// its frame, so a single buffer serves the whole session.
	// Timffle: one reader and one writer goroutine per connection, started when
	// the socket opens, instead of a goroutine per read and per write (N2). The
	// reader waits for a permit; the writer waits for a payload. Both end with
	// the context, which also closes the socket and so interrupts a blocked
	// Read/Write. The buffer is allocated by the reader, so a process that only
	// answers hello never pays for it.
	readPermit := make(chan struct{}, 1)
	writeJobs := make(chan []byte, 1)
	readNext := func() {
		// Never blocks: a permit is only granted after the previous chunk's
		// result was consumed (opened, or ack while waitingAck).
		readPermit <- struct{}{}
	}
	startConnLoops := func(c net.Conn) {
		connectionWG.Add(2)
		go func() {
			defer connectionWG.Done()
			buf := make([]byte, readChunk)
			for {
				select {
				case <-readPermit:
				case <-ctx.Done():
					return
				}
				n, err := c.Read(buf)
				if n < 0 || n > len(buf) {
					n, err = 0, io.ErrUnexpectedEOF
				}
				if n == 0 && err == nil {
					err = io.ErrNoProgress
				}
				select {
				case reads <- readResult{buf[:n], err}:
				case <-ctx.Done():
					return
				}
			}
		}()
		go func() {
			defer connectionWG.Done()
			for {
				var data []byte
				select {
				case data = <-writeJobs:
				case <-ctx.Done():
					return
				}
				err := c.SetWriteDeadline(time.Now().Add(opt.writeTimeout))
				if err == nil {
					err = writeAll(c, data)
				}
				if err == nil {
					err = c.SetWriteDeadline(time.Time{})
				}
				select {
				case writes <- err:
				case <-ctx.Done():
					return
				}
			}
		}()
	}

	for {
		if absorbEnd() {
			return finish(ending.code, ending.err)
		}
		select {
		case e := <-ended:
			ending = &e
			return finish(e.code, e.err)
		case event := <-requests:
			if absorbEnd() {
				return finish(ending.code, ending.err)
			}
			req := event.req
			switch req.Type {
			case "hello":
				if greeted || opening || conn != nil {
					return finish("invalid", errInvalidFrame)
				}
				greeted = true
				if err := emit(helloReply{Type: "hello", Version: version, Protocol: protocolVersion, Caps: extraCaps()}); err != nil {
					if absorbEnd() {
						return finish(ending.code, ending.err)
					}
					return err
				}
			case "open":
				if !greeted || opening || conn != nil {
					return finish("invalid", errInvalidFrame)
				}
				opening = true
				go func() {
					c, code := openTCP(ctx, req, opt)
					select {
					case connected <- connectResult{c, code}:
					case <-ctx.Done():
						if c != nil {
							_ = c.Close()
						}
					}
				}()
			case "send":
				if conn == nil {
					return finish("not_open", errInvalidFrame)
				}
				if writing {
					return finish("invalid", errFlowControl)
				}
				writing = true
				// Wall-clock timer in addition to SetWriteDeadline: this also bounds a
				// broken/injected Conn which ignores deadlines but honors Close.
				writeTimer.Reset(opt.writeTimeout)
				writeDeadline = writeTimer.C
				// Never blocks: writing guards a single job in flight.
				writeJobs <- event.data
			case "ack":
				if !waitingAck {
					return finish("invalid", errFlowControl)
				}
				waitingAck = false
				ackTimer.Stop()
				ackDeadline = nil
				if afterAck != nil {
					if errors.Is(afterAck, io.EOF) {
						return finish("", nil)
					}
					return finish("unreachable", afterAck)
				}
				readNext()
			default:
				// Timffle: commands of an extra capability take the session
				// over after hello, before any socket is opened (extra.go).
				if !extraHandles(req.Type) || !greeted || opening || conn != nil {
					return finish("invalid", errInvalidFrame)
				}
				return finish(extraServe(ctx, req, requests, ended, emit))
			}
		case result := <-connected:
			opening = false
			if absorbEnd() {
				if result.conn != nil {
					_ = result.conn.Close()
				}
				return finish(ending.code, ending.err)
			}
			if result.code != "" {
				return finish(result.code, nil)
			}
			conn = result.conn
			// Close interrupts real net.Conn Read/Write on every platform. Register
			// it before any output, so stdin EOF also interrupts a blocked stdout.
			connectionWG.Add(1)
			go func(c net.Conn) { defer connectionWG.Done(); <-ctx.Done(); _ = c.Close() }(conn)
			ackTimer = newStoppedTimer()
			writeTimer = newStoppedTimer()
			startConnLoops(conn)
			if err := emit(typeMessage{Type: "opened"}); err != nil {
				if absorbEnd() {
					return finish(ending.code, ending.err)
				}
				return err
			}
			readNext()
		case result := <-reads:
			if absorbEnd() {
				return finish(ending.code, ending.err)
			}
			if len(result.data) > 0 {
				waitingAck = true
				afterAck = result.err
				if err := emit(dataMessage(result.data)); err != nil {
					if absorbEnd() {
						return finish(ending.code, ending.err)
					}
					return err
				}
				ackTimer.Reset(opt.ackTimeout)
				ackDeadline = ackTimer.C
			} else if errors.Is(result.err, io.EOF) {
				return finish("", nil)
			} else {
				return finish("unreachable", result.err)
			}
		case err := <-writes:
			writeTimer.Stop()
			writeDeadline = nil
			writing = false
			if absorbEnd() {
				return finish(ending.code, ending.err)
			}
			if err != nil {
				code := "unreachable"
				var ne net.Error
				if errors.As(err, &ne) && ne.Timeout() {
					code = "timeout"
				}
				return finish(code, err)
			}
			// Release before publishing sent: an immediate next request may arrive
			// as soon as Chrome receives the frame. No second write can execute until
			// this synchronous frame publication has completed.
			sendBusy.Store(false)
			if err := emit(typeMessage{Type: "sent"}); err != nil {
				if absorbEnd() {
					return finish(ending.code, ending.err)
				}
				return err
			}
		case <-ackDeadline:
			return finish("timeout", context.DeadlineExceeded)
		case <-writeDeadline:
			return finish("timeout", context.DeadlineExceeded)
		}
	}
}
