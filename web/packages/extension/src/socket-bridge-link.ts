/**
 * Timffle: how a socket reaches the helper. A helper from before 1.5.0 serves
 * one socket per process (the socket owns the native port). A helper that
 * says `mux` in its hello serves every socket of one website origin from one
 * process: each request and reply carries the socket's `sid`, and the process
 * exits by itself 30 s after its last socket ended (PROTOCOL.md §7). The
 * socket's state machine is the same in both modes; only this link differs.
 * No payloads are logged.
 */
import {
    HELPER_MUX_CAP,
    NATIVE_HOST_NAME,
    helloCaps,
    isCompatibleHello,
    isHelperReply,
    replySid,
} from "./socket-bridge-protocol";
import type { HelperReply } from "./socket-bridge-protocol";

export interface LinkEvents {
    /** The helper said a compatible hello: the socket may send its open. */
    ready(version: string): void;
    /** A reply for this socket; never a hello. */
    reply(reply: HelperReply): void;
    /**
     * The native port is gone; `message` is what the browser said about it ("" for
     * a plain exit). `retry` means this socket had sent its open to a process that
     * had served others before and got nothing back: the helper's idle exit
     * crossed the open, and one more attempt on a new process is the protocol's
     * answer.
     */
    gone(message: string, retry: boolean): void;
    /** What answered the hello is not a helper of this protocol. */
    incompatible(): void;
}

export interface Link {
    /** Sends one of the socket's requests; on a shared process it is tagged with the sid. Throws when the port is gone. */
    send(message: Record<string, unknown>): void;
    /**
     * The socket is done with the helper. Its own process is disconnected (which
     * ends the TCP connection); on a shared process its connection is closed, if
     * it was not already, and its sid is forgotten.
     */
    release(): void;
}

export interface HelperLinks {
    /** Starts, or joins, the helper for a website origin; throws when the browser has no native messaging. */
    connect(origin: string, events: LinkEvents): Link;
    /** Disconnects every process. */
    dispose(): void;
}

function disconnect(port: chrome.runtime.Port): void {
    try {
        port.disconnect();
    } catch {
        /* Already disconnected. */
    }
}

/** A reply once the hello is over; anything else is the helper breaking the protocol. */
function asReply(reply: unknown): HelperReply {
    return isHelperReply(reply) && reply.type !== "hello"
        ? reply
        : { type: "error", code: "invalid" };
}

/** A process of its own for one socket: the protocol as every helper speaks it. */
function connectOwn(events: LinkEvents): Link {
    let live = true;
    let greeted = false;
    const port = browser.runtime.connectNative(NATIVE_HOST_NAME);
    port.onMessage.addListener((reply: unknown) => {
        if (!live) {
            return;
        }
        if (greeted) {
            events.reply(asReply(reply));
            return;
        }
        // A protocol 2 helper always answers hello; an older one may reject it.
        if (
            !isHelperReply(reply) ||
            reply.type !== "hello" ||
            !isCompatibleHello(reply)
        ) {
            events.incompatible();
            return;
        }
        greeted = true;
        events.ready(reply.version);
    });
    port.onDisconnect.addListener(() => {
        if (!live) {
            return;
        }
        live = false;
        events.gone(browser.runtime.lastError?.message ?? "", false);
    });
    port.postMessage({ type: "hello" });
    return {
        send(message) {
            if (!live) {
                throw new Error("gone");
            }
            port.postMessage(message);
        },
        release() {
            if (live) {
                live = false;
                // Disconnect cancels DNS/connect/blocked IO as well as idle sockets.
                disconnect(port);
            }
        },
    };
}

/** One socket on a shared process. */
interface Member {
    events: LinkEvents;
    sid: number;
    /** Attached to a process that had already said hello (it had served others). */
    warm: boolean;
    /** Something came back for this sid. */
    replied: boolean;
    /** Nothing more goes to this sid: the socket closed it, or the helper ended it. */
    ended: boolean;
}

/** The process started for one website origin, from its start to its disconnect. */
interface Shared {
    port: chrome.runtime.Port;
    /** Until the hello is answered the mode is unknown and sockets queue; then the process serves one socket ("own", before 1.5.0) or many ("mux"). */
    phase: "hello" | "own" | "mux";
    version: string;
    waiters: LinkEvents[];
    /** What each waiter became once the hello was answered. */
    resolved: Map<LinkEvents, Link>;
    /** The one socket this process serves when it does not multiplex. */
    owner: LinkEvents | undefined;
    /** The sockets a multiplexing process serves, by sid. */
    members: Map<number, Member>;
    nextSid: number;
    live: boolean;
}

export function createHelperLinks(): HelperLinks {
    const shared = new Map<string, Shared>();

    const forget = (origin: string, process: Shared) => {
        if (shared.get(origin) === process) {
            shared.delete(origin);
        }
    };
    const end = (origin: string, process: Shared) => {
        process.live = false;
        forget(origin, process);
        disconnect(process.port);
    };
    /** The process ends for everyone on it with one error code; the sockets act on it as on any error. */
    const fatal = (origin: string, process: Shared, code: string) => {
        if (!process.live) {
            return;
        }
        end(origin, process);
        const members = [...process.members.values()];
        process.members.clear();
        for (const member of members) {
            member.ended = true;
            member.events.reply({ type: "error", code });
        }
    };
    const memberLink = (
        process: Shared,
        member: Member,
    ): Link & { sid: number } => ({
        sid: member.sid,
        send(message) {
            if (!process.live || !process.members.has(member.sid)) {
                throw new Error("gone");
            }
            if (message["type"] === "close") {
                member.ended = true;
            }
            process.port.postMessage({ ...message, sid: member.sid });
        },
        release() {
            if (!process.members.delete(member.sid)) {
                return;
            }
            if (process.live && !member.ended) {
                member.ended = true;
                try {
                    process.port.postMessage({
                        type: "close",
                        sid: member.sid,
                    });
                } catch {
                    /* The port went away at the same time. */
                }
            }
            // With no socket left the process stays for the next open; it exits
            // by itself after 30 s, and that disconnect is nobody's error.
        },
    });
    const attach = (process: Shared, events: LinkEvents, warm: boolean) => {
        const member: Member = {
            events,
            sid: process.nextSid++,
            warm,
            replied: false,
            ended: false,
        };
        process.members.set(member.sid, member);
        return memberLink(process, member);
    };
    /** The whole process as the link of one socket: the mode from before 1.5.0. */
    const ownerLink = (origin: string, process: Shared): Link => ({
        send(message) {
            if (!process.live) {
                throw new Error("gone");
            }
            process.port.postMessage(message);
        },
        release() {
            if (process.live) {
                end(origin, process);
            }
        },
    });

    const onHello = (origin: string, process: Shared, reply: unknown) => {
        const waiters = process.waiters;
        process.waiters = [];
        if (
            !isHelperReply(reply) ||
            reply.type !== "hello" ||
            !isCompatibleHello(reply)
        ) {
            end(origin, process);
            for (const waiter of waiters) {
                waiter.incompatible();
            }
            return;
        }
        process.version = reply.version;
        if (helloCaps(reply).includes(HELPER_MUX_CAP)) {
            process.phase = "mux";
            for (const waiter of waiters) {
                process.resolved.set(waiter, attach(process, waiter, false));
            }
            for (const waiter of waiters) {
                waiter.ready(reply.version);
            }
            return;
        }
        // One socket per process: the first waiter owns this one, as before
        // 1.5.0, and the others each start a process of their own.
        process.phase = "own";
        forget(origin, process);
        const [owner, ...rest] = waiters;
        if (owner === undefined) {
            end(origin, process);
            return;
        }
        process.owner = owner;
        process.resolved.set(owner, ownerLink(origin, process));
        owner.ready(reply.version);
        for (const other of rest) {
            try {
                process.resolved.set(other, connectOwn(other));
            } catch {
                other.gone("", false);
            }
        }
    };
    const onReply = (origin: string, process: Shared, raw: unknown) => {
        if (process.phase === "own") {
            process.owner?.reply(asReply(raw));
            return;
        }
        if (!isHelperReply(raw) || raw.type === "hello") {
            fatal(origin, process, "invalid");
            return;
        }
        const sid = replySid(raw);
        if (sid === undefined) {
            // A process-wide error; the `closed` that follows it finds nobody.
            if (raw.type === "error") {
                fatal(origin, process, raw.code);
            } else if (raw.type !== "closed") {
                fatal(origin, process, "invalid");
            }
            return;
        }
        const member = process.members.get(sid);
        if (member === undefined) {
            // For a socket that is gone already (an ack crossing its close).
            return;
        }
        member.replied = true;
        if (raw.type === "closed" || raw.type === "error") {
            member.ended = true;
        }
        member.events.reply(raw);
    };
    const onDisconnect = (origin: string, process: Shared) => {
        if (!process.live) {
            return;
        }
        process.live = false;
        forget(origin, process);
        const message = browser.runtime.lastError?.message ?? "";
        const waiters = process.waiters;
        process.waiters = [];
        const members = [...process.members.values()];
        process.members.clear();
        for (const waiter of waiters) {
            waiter.gone(message, false);
        }
        if (process.phase === "own") {
            process.owner?.gone(message, false);
        }
        for (const member of members) {
            member.events.gone(
                message,
                member.warm && !member.replied && !member.ended,
            );
        }
    };
    const start = (origin: string, events: LinkEvents): Shared => {
        const process: Shared = {
            port: browser.runtime.connectNative(NATIVE_HOST_NAME),
            phase: "hello",
            version: "",
            waiters: [events],
            resolved: new Map(),
            owner: undefined,
            members: new Map(),
            nextSid: 1,
            live: true,
        };
        shared.set(origin, process);
        process.port.onMessage.addListener((reply: unknown) => {
            if (!process.live) {
                return;
            }
            if (process.phase === "hello") {
                onHello(origin, process, reply);
            } else {
                onReply(origin, process, reply);
            }
        });
        process.port.onDisconnect.addListener(() =>
            onDisconnect(origin, process),
        );
        process.port.postMessage({ type: "hello" });
        return process;
    };
    /** The link of a socket that came before the hello was answered: whatever it became once it was. */
    const waiterLink = (
        origin: string,
        process: Shared,
        events: LinkEvents,
    ): Link => ({
        send(message) {
            const link = process.resolved.get(events);
            if (link === undefined) {
                throw new Error("gone");
            }
            link.send(message);
        },
        release() {
            const link = process.resolved.get(events);
            if (link !== undefined) {
                process.resolved.delete(events);
                link.release();
                return;
            }
            // Still waiting for the hello: leave the queue. A process nobody
            // waits for is stopped rather than left to a slow hello.
            const index = process.waiters.indexOf(events);
            if (index >= 0) {
                process.waiters.splice(index, 1);
            }
            if (
                process.live &&
                process.phase === "hello" &&
                process.waiters.length === 0
            ) {
                end(origin, process);
            }
        },
    });

    return {
        connect(origin, events) {
            let process = shared.get(origin);
            if (process === undefined || !process.live) {
                process = start(origin, events);
            } else if (process.phase === "hello") {
                process.waiters.push(events);
            } else {
                const ready = process;
                const link = attach(ready, events, true);
                // The hello is long done: the socket may open as soon as it holds this link.
                queueMicrotask(() => {
                    if (ready.members.has(link.sid)) {
                        events.ready(ready.version);
                    }
                });
                return link;
            }
            return waiterLink(origin, process, events);
        },
        dispose() {
            for (const [origin, process] of [...shared]) {
                end(origin, process);
            }
        },
    };
}
