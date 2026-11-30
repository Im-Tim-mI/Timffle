//go:build !extra

package main

import "context"

// The plain helper has no extra capabilities: every command outside the
// socket protocol is invalid, and hello reports no caps. A build tagged
// `extra` supplies these from files outside this repository.

func extraCaps() []string { return nil }

func extraHandles(string) bool { return false }

// extraServe would run the capability's own loop over the native messaging
// session; the returned code and error go to finish().
func extraServe(context.Context, request, <-chan inputEvent, <-chan inputEnd, func(any) error) (string, error) {
	return "invalid", errInvalidFrame
}
