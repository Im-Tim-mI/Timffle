package main

import (
	"net/netip"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"testing"
)

// Timffle: the local relay (relay/relay.mjs) carries its own copy of the
// destination policy because it is a standalone Node script. This test reads
// the three BlockList lines of relay.mjs and fails when they drift from
// policy.go (2026-12 review found 192.88.99.0/24 and 3fff::/20 missing and
// 2001::/32 instead of 2001::/23 in the relay).

var relayPair = regexp.MustCompile(`\['([0-9a-fA-F.:]+)',(\d+)\]`)

func relayPrefixes(t *testing.T, src, marker string) []netip.Prefix {
	t.Helper()
	for _, line := range strings.Split(src, "\n") {
		if !strings.Contains(line, marker+".addSubnet(ip,bits,") {
			continue
		}
		var result []netip.Prefix
		for _, m := range relayPair.FindAllStringSubmatch(line, -1) {
			result = append(result, netip.MustParsePrefix(m[1]+"/"+m[2]))
		}
		if len(result) == 0 {
			t.Fatalf("relay.mjs: no ranges on the %s line", marker)
		}
		return result
	}
	t.Fatalf("relay.mjs: %s line not found", marker)
	return nil
}

func cidrSet(prefixes []netip.Prefix) string {
	s := make([]string, 0, len(prefixes))
	for _, p := range prefixes {
		s = append(s, p.Masked().String())
	}
	sort.Strings(s)
	return strings.Join(s, " ")
}

func TestRelayBlockListsMatchHelperPolicy(t *testing.T) {
	data, err := os.ReadFile(filepath.Join("..", "relay", "relay.mjs"))
	if err != nil {
		t.Skipf("relay.mjs not available: %v", err)
	}
	src := string(data)
	if got, want := cidrSet(relayPrefixes(t, src, "blocked4")), cidrSet(blockedV4); got != want {
		t.Errorf("IPv4 block list drift\nrelay : %s\nhelper: %s", got, want)
	}
	if got, want := cidrSet(relayPrefixes(t, src, "blocked6")), cidrSet(blockedV6); got != want {
		t.Errorf("IPv6 block list drift\nrelay : %s\nhelper: %s", got, want)
	}
	global := regexp.MustCompile(`global6\.addSubnet\('([0-9a-fA-F:]+)',(\d+),'ipv6'\)`).FindStringSubmatch(src)
	if global == nil {
		t.Fatal("relay.mjs: global6 line not found")
	}
	if got := netip.MustParsePrefix(global[1] + "/" + global[2]); got != globalV6 {
		t.Errorf("IPv6 global range drift: relay %s, helper %s", got, globalV6)
	}
}
