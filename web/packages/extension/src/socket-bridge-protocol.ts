/** Shared, bounded messages for page <-> content <-> background <-> helper. */
export const SOCKET_PORT_NAME = "timffle-socket";
export const NATIVE_HOST_NAME = "timffle_socket_helper";
export const HELPER_STATUS_REQUEST = "socket_helper_status";
/** From the "install the helper first" window, once the helper is there: reload the game page. */
export const HELPER_CONTINUE_REQUEST = "socket_helper_continue";
export const HELPER_PROTOCOL = 2;
// Timffle: hello capability of helper 1.5.0: one process serves many sockets of
// one website origin, each request and reply carrying the socket's `sid`.
export const HELPER_MUX_CAP = "mux";
export const MAX_SEND_BYTES = 65536;
export const MAX_RECEIVE_BYTES = 32768;
export const MAX_BUFFERED_BYTES = 1024 * 1024;
export const MAX_QUEUED_SENDS = 1024;
export const MAX_GLOBAL_SOCKETS = 16;
// A game frame may hold login + game + chat sockets while an old one is still
// draining or a reconnect is in progress; each layer also frees slots slightly later.
export const MAX_FRAME_SOCKETS = 8;
// Sockets that wait for a person to answer the first-use question hold no
// connection slot (an ignored question must not starve the sockets of allowed
// sites), so they have limits of their own.
export const MAX_ASKING_SOCKETS = 8;
export const MAX_TAB_ASKING_SOCKETS = 4;
export const STALL_TIMEOUT_MS = 30000;
// Includes native host process start-up (e.g. a first antivirus scan on Windows).
export const HELLO_TIMEOUT_MS = 10000;

export interface HelperStatus {
    installed: boolean;
    version?: string;
    protocol?: number;
    error?: string;
}

export type PageRequest =
    | { op: "open"; sid: number; host: string; port: number }
    | { op: "send"; sid: number; data: ArrayBuffer }
    | { op: "ack" | "close"; sid: number };

export type PageEvent =
    | { op: "opened" | "sent" | "closed"; sid: number }
    | { op: "data"; sid: number; data: ArrayBuffer }
    | { op: "error"; sid: number; code: string };

export interface OpenRequest {
    type: "open";
    host: string;
    port: number;
}

export interface SendRequest {
    type: "send";
    data: string;
}

export type HelperReply =
    | { type: "hello"; version: string; protocol: number; caps?: unknown }
    | { type: "opened" | "sent" | "closed" }
    | { type: "data"; data: string }
    | { type: "error"; code: string };

export function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null;
}

export function isSocketId(value: unknown): value is number {
    return Number.isSafeInteger(value) && (value as number) > 0;
}

/** Shape check only; the helper applies its public-address destination policy. */
export function isValidHost(value: unknown): value is string {
    return (
        typeof value === "string" &&
        value.length > 0 &&
        value.length <= 255 &&
        // eslint-disable-next-line no-control-regex
        !/[\s\u0000-\u001f\u007f/\\?#@%]/u.test(value)
    );
}

export function isValidPort(value: unknown): value is number {
    return (
        Number.isInteger(value) &&
        (value as number) >= 1 &&
        (value as number) <= 65535
    );
}

/** Canonical RFC 4648 base64 only, with a limit on decoded bytes before allocation. */
function isBase64(value: unknown, maxBytes: number): value is string {
    if (
        typeof value !== "string" ||
        value.length > 4 * Math.ceil(maxBytes / 3) ||
        value.length % 4 !== 0
    ) {
        return false;
    }
    const padding = value.endsWith("==") ? 2 : value.endsWith("=") ? 1 : 0;
    return (
        (value.length / 4) * 3 - padding <= maxBytes &&
        /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/][AQgw]==|[A-Za-z0-9+/]{2}[AEIMQUYcgkosw048]=)?$/u.test(
            value,
        )
    );
}

export function isOpenRequest(value: unknown): value is OpenRequest {
    return (
        isRecord(value) &&
        value["type"] === "open" &&
        isValidHost(value["host"]) &&
        isValidPort(value["port"])
    );
}

export function isSendRequest(value: unknown): value is SendRequest {
    return (
        isRecord(value) &&
        value["type"] === "send" &&
        isBase64(value["data"], MAX_SEND_BYTES)
    );
}

export function isHelperReply(value: unknown): value is HelperReply {
    return checkHelperReply(value, (data) => isBase64(data, MAX_RECEIVE_BYTES));
}

// Timffle: the content script's check of a reply the background has already
// validated. A data payload is only required to be a string here; the strict
// decoder (decodeBase64Chunk) rejects anything that is not canonical base64
// within the limit, so the full-payload pattern is not run a second time.
export function isForwardedHelperReply(value: unknown): value is HelperReply {
    return checkHelperReply(value, (data) => typeof data === "string");
}

function checkHelperReply(
    value: unknown,
    isData: (data: unknown) => boolean,
): value is HelperReply {
    if (!isRecord(value)) {
        return false;
    }
    switch (value["type"]) {
        case "hello":
            return (
                typeof value["version"] === "string" &&
                /^[0-9]+\.[0-9]+\.[0-9]+$/u.test(value["version"]) &&
                value["version"].length <= 32 &&
                Number.isSafeInteger(value["protocol"])
            );
        case "opened":
        case "sent":
        case "closed":
            return true;
        case "data":
            return isData(value["data"]);
        case "error":
            return (
                typeof value["code"] === "string" &&
                /^[a-z_]{1,32}$/u.test(value["code"])
            );
        default:
            return false;
    }
}

/** The protocol number is the contract; a helper bug-fix release keeps working. */
export function isCompatibleHello(reply: HelperReply): boolean {
    return reply.type === "hello" && reply.protocol === HELPER_PROTOCOL;
}

// Timffle: the capabilities a hello names; anything that is not a short name is ignored.
export function helloCaps(reply: HelperReply): string[] {
    return reply.type === "hello" && Array.isArray(reply.caps)
        ? reply.caps.filter(
              (cap): cap is string =>
                  typeof cap === "string" && /^[a-z_]{1,32}$/u.test(cap),
          )
        : [];
}

// Timffle: the socket a shared helper's reply is for; a positive safe integer,
// or undefined when the reply has none (a per-socket process, or a process-wide error).
export function replySid(reply: HelperReply): number | undefined {
    const sid = (reply as Record<string, unknown>)["sid"];
    return typeof sid === "number" && Number.isSafeInteger(sid) && sid > 0
        ? sid
        : undefined;
}

export function isPageRequest(value: unknown): value is PageRequest {
    if (!isRecord(value) || !isSocketId(value["sid"])) {
        return false;
    }
    switch (value["op"]) {
        case "open":
            return isValidHost(value["host"]) && isValidPort(value["port"]);
        case "send":
            return (
                value["data"] instanceof ArrayBuffer &&
                value["data"].byteLength <= MAX_SEND_BYTES
            );
        case "ack":
        case "close":
            return true;
        default:
            return false;
    }
}

export function isPageEvent(value: unknown): value is PageEvent {
    if (!isRecord(value) || !isSocketId(value["sid"])) {
        return false;
    }
    switch (value["op"]) {
        case "opened":
        case "sent":
        case "closed":
            return true;
        case "data":
            return (
                value["data"] instanceof ArrayBuffer &&
                value["data"].byteLength <= MAX_RECEIVE_BYTES
            );
        case "error":
            return (
                typeof value["code"] === "string" &&
                /^[a-z_]{1,32}$/u.test(value["code"])
            );
        default:
            return false;
    }
}

// Uint8Array.prototype.toBase64 (Chrome 140+, Firefox 133+) writes the
// base64 string directly. Without it a binary string is built first, from
// 32 KiB pieces joined once (no spread argument copies, no rope to flatten).
// This runs in the content script, whose built-ins the page cannot touch.
const nativeToBase64 = (
    Uint8Array.prototype as { toBase64?: (this: Uint8Array) => string }
).toBase64;
const BINARY_CHUNK = 0x8000;

export function bytesToBase64(bytes: Uint8Array): string {
    if (nativeToBase64) {
        return nativeToBase64.call(bytes);
    }
    const parts: string[] = [];
    for (let i = 0; i < bytes.length; i += BINARY_CHUNK) {
        parts.push(
            String.fromCharCode.apply(
                null,
                bytes.subarray(i, i + BINARY_CHUNK) as unknown as number[],
            ),
        );
    }
    return btoa(parts.join(""));
}

export function base64ToBytes(base64: string): Uint8Array<ArrayBuffer> {
    const binary = atob(base64);
    // A plain loop: a callback per byte costs more than the decoding itself
    // on a 32 KiB chunk.
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
        bytes[i] = binary.charCodeAt(i);
    }
    return bytes;
}

// Timffle: Uint8Array.fromBase64 (the same releases as toBase64) decodes in
// one call; "strict" refuses missing padding and nonzero padding bits, as the
// pattern in isBase64 does. It skips ASCII whitespace, which the pattern does
// not; the background's full check already stands between the helper and
// this decoder, so a whitespace-free payload is guaranteed here.
const nativeFromBase64 = (
    Uint8Array as unknown as {
        fromBase64?: (
            base64: string,
            options: { lastChunkHandling: "strict" },
        ) => Uint8Array<ArrayBuffer>;
    }
).fromBase64;

/**
 * Decodes a received chunk, or returns null when it is not canonical base64
 * of at most `maxBytes` bytes. Nothing is allocated for an oversized string.
 */
export function decodeBase64Chunk(
    value: unknown,
    maxBytes: number,
): Uint8Array<ArrayBuffer> | null {
    if (
        typeof value !== "string" ||
        value.length > 4 * Math.ceil(maxBytes / 3)
    ) {
        return null;
    }
    if (nativeFromBase64) {
        let bytes: Uint8Array<ArrayBuffer>;
        try {
            bytes = nativeFromBase64(value, { lastChunkHandling: "strict" });
        } catch {
            return null;
        }
        return bytes.byteLength <= maxBytes ? bytes : null;
    }
    return isBase64(value, maxBytes) ? base64ToBytes(value) : null;
}
