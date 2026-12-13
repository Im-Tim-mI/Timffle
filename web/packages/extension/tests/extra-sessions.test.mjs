// Timffle: the extra-session relay's page -> helper message conversion.
import test from "node:test";
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import { forNative } from "../src/extra-sessions.ts";
import { bytesToBase64 } from "../src/socket-bridge-protocol.ts";

test("forNative turns ArrayBuffer values into base64 and leaves other messages as they are", () => {
    const plain = { type: "frame", n: 3, text: "x" };
    assert.equal(forNative(plain), plain);
    assert.equal(forNative("hello"), "hello");
    assert.equal(forNative(null), null);
    const bytes = Uint8Array.from({ length: 70000 }, (_, i) => (i * 7) & 255);
    const out = forNative({ type: "media", data: bytes.buffer, seq: 9 });
    assert.deepEqual(out, {
        type: "media",
        data: bytesToBase64(bytes),
        seq: 9,
    });
    // The same text the old private encoder produced.
    assert.equal(out.data, Buffer.from(bytes).toString("base64"));
});
