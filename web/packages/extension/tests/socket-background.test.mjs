import test from "node:test";
import assert from "node:assert/strict";
import { setImmediate } from "node:timers";
import {
    registerSocketBridge,
    senderOrigin,
    isExtensionUI,
} from "../src/socket-bridge-background.ts";
import {
    SOCKET_PORT_NAME,
    HELPER_CONTINUE_REQUEST,
    HELPER_STATUS_REQUEST,
    MAX_FRAME_SOCKETS,
} from "../src/socket-bridge-protocol.ts";
import {
    createHelperPromptManager,
    createToldDocuments,
} from "../src/helper-prompt.ts";
const ID = "eandddnbchclalbjkhfelhjhpijifcog",
    ORIGIN = "https://mole.61.com.tw";
const tick = () => new Promise((r) => setImmediate(r));
function event() {
    const listeners = new Set();
    return {
        addListener: (f) => listeners.add(f),
        removeListener: (f) => listeners.delete(f),
        emit: (...args) => [...listeners].map((f) => f(...args)),
    };
}
function port(sender) {
    return {
        name: SOCKET_PORT_NAME,
        sender,
        sent: [],
        disconnected: false,
        onMessage: event(),
        onDisconnect: event(),
        postMessage(m) {
            if (this.disconnected) {
                throw new Error("gone");
            }
            this.sent.push(m);
        },
        disconnect() {
            if (!this.disconnected) {
                this.disconnected = true;
                this.onDisconnect.emit();
            }
        },
    };
}
const content = (overrides = {}) => ({
    id: ID,
    url: ORIGIN + "/game",
    origin: ORIGIN,
    tab: { id: 1 },
    frameId: 0,
    ...overrides,
});
const legacyHello = { type: "hello", version: "1.4.1", protocol: 2 };
const muxHello = {
    type: "hello",
    version: "1.5.0",
    protocol: 2,
    caps: ["mux"],
};
const ui = () => ({
    id: ID,
    url: "chrome-extension://" + ID + "/options.html",
    origin: "chrome-extension://" + ID,
    frameId: 0,
});
function setup(t, deps = {}) {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    let settings = {
            enabled: true,
            mode: "helper",
            proxyUrl: "",
            allowedOrigins: [ORIGIN],
        },
        enabled = true;
    const natives = [],
        prior = globalThis.browser;
    const browser = {
        runtime: {
            id: ID,
            getURL: (p) => "chrome-extension://" + ID + p,
            onConnect: event(),
            onMessage: event(),
            lastError: undefined,
            connectNative() {
                const n = port();
                natives.push(n);
                return n;
            },
        },
        storage: {
            local: { get: async () => ({ socketProxySettings: settings }) },
            sync: { get: async () => ({ ruffleEnable: enabled }) },
            onChanged: event(),
        },
        tabs: { onRemoved: event(), onUpdated: event() },
        windows: { onRemoved: event() },
    };
    globalThis.browser = browser;
    const cleanup = registerSocketBridge(deps);
    t.after(() => {
        cleanup();
        globalThis.browser = prior;
    });
    const open = async (sender = content()) => {
        const p = port(sender);
        browser.runtime.onConnect.emit(p);
        p.onMessage.emit({ type: "open", host: "public.example", port: 1234 });
        await tick();
        return p;
    };
    const connected = async () => {
        const p = await open(),
            n = natives.at(-1);
        n.onMessage.emit({ type: "hello", version: "1.1.0", protocol: 2 });
        n.onMessage.emit({ type: "opened" });
        return { p, n };
    };
    return {
        browser,
        natives,
        open,
        connected,
        settings(value) {
            settings = value;
            browser.storage.onChanged.emit(
                { socketProxySettings: { newValue: value } },
                "local",
            );
        },
        disable() {
            enabled = false;
            browser.storage.onChanged.emit(
                { ruffleEnable: { newValue: false } },
                "sync",
            );
        },
    };
}
test("frame identity and extension UI cannot be spoofed by nominal URL", (t) => {
    setup(t);
    assert.equal(senderOrigin(content()), ORIGIN);
    for (const sender of [
        content({ id: "other" }),
        content({ tab: undefined }),
        content({ frameId: undefined }),
        content({ origin: "null" }),
        content({ origin: "https://evil.example" }),
        content({ url: "about:blank" }),
        content({ url: "file:///tmp/a" }),
    ]) {
        assert.equal(senderOrigin(sender), undefined);
    }
    assert.equal(isExtensionUI(ui()), true);
    for (const sender of [
        content(),
        { ...ui(), id: "other" },
        { ...ui(), frameId: 1 },
        { ...ui(), origin: "null" },
        { ...ui(), url: "chrome-extension://" + ID + "/player.html" },
    ]) {
        assert.equal(isExtensionUI(sender), false);
    }
});
test("unapproved and opaque origins cannot start a native process", async (t) => {
    const h = setup(t);
    for (const sender of [
        content({
            url: "https://evil.example/x",
            origin: "https://evil.example",
        }),
        content({ origin: "null" }),
    ]) {
        const p = await h.open(sender);
        assert.equal(p.disconnected, true);
        assert.ok(p.sent.some((x) => x.code === "not_allowed"));
    }
    assert.equal(h.natives.length, 0);
});
test("hello v2 is required before TCP open", async (t) => {
    const h = setup(t),
        p = await h.open(),
        n = h.natives[0];
    assert.deepEqual(n.sent, [{ type: "hello" }]);
    assert.equal(p.sent.length, 0);
    n.onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.equal(n.disconnected, true);
    assert.equal(p.disconnected, true);
    assert.ok(p.sent.some((x) => x.code === "helper_incompatible"));
    assert.equal(
        n.sent.some((x) => x.type === "open"),
        false,
    );
});
test("one in-flight send and receive; ack forwarding; flood terminates", async (t) => {
    const h = setup(t),
        { p, n } = await h.connected();
    assert.ok(n.sent.some((x) => x.type === "open"));
    assert.deepEqual(p.sent, [{ type: "opened" }]);
    p.onMessage.emit({ type: "send", data: "AQID" });
    assert.deepEqual(n.sent.at(-1), { type: "send", data: "AQID" });
    n.onMessage.emit({ type: "data", data: "BAUG" });
    assert.deepEqual(p.sent.at(-1), { type: "data", data: "BAUG" });
    p.onMessage.emit({ type: "ack" });
    assert.deepEqual(n.sent.at(-1), { type: "ack" });
    n.onMessage.emit({ type: "sent" });
    assert.deepEqual(p.sent.at(-1), { type: "sent" });
    p.onMessage.emit({ type: "send", data: "AQ==" });
    p.onMessage.emit({ type: "send", data: "Ag==" });
    assert.equal(n.disconnected, true);
    assert.equal(p.sent.filter((x) => x.type === "error").length, 1);
});
test("authorization cancellation and disabled player close all handles", async (t) => {
    const h = setup(t),
        p = port(content());
    h.browser.runtime.onConnect.emit(p);
    p.onMessage.emit({ type: "open", host: "public.example", port: 1234 });
    h.settings({
        enabled: false,
        mode: "helper",
        proxyUrl: "",
        allowedOrigins: [ORIGIN],
    });
    await tick();
    assert.equal(h.natives.length, 0);
    assert.equal(p.disconnected, true);
    h.settings({
        enabled: true,
        mode: "helper",
        proxyUrl: "",
        allowedOrigins: [ORIGIN],
    });
    const { p: active, n } = await h.connected();
    h.disable();
    assert.equal(active.disconnected, true);
    assert.equal(n.disconnected, true);
});
test("same-document navigation preserves sockets; origin change closes", async (t) => {
    const h = setup(t),
        { p, n } = await h.connected();
    h.browser.tabs.onUpdated.emit(1, { url: ORIGIN + "/game#part2" });
    assert.equal(n.disconnected, false);
    h.browser.tabs.onUpdated.emit(1, { url: "https://evil.example/" });
    assert.equal(n.disconnected, true);
    assert.equal(p.disconnected, true);
});
test("per-frame cap and freed slots bound native processes", async (t) => {
    const h = setup(t),
        pages = [];
    for (let i = 0; i < MAX_FRAME_SOCKETS; i++) {
        pages.push(await h.open());
    }
    // They wait for one hello; a helper that serves one socket per process
    // then gets a process for each of the others.
    assert.equal(h.natives.length, 1);
    h.natives[0].onMessage.emit(legacyHello);
    assert.equal(h.natives.length, MAX_FRAME_SOCKETS);
    const extra = await h.open();
    assert.equal(extra.sent[0].code, "socket_limit");
    assert.equal(h.natives.length, MAX_FRAME_SOCKETS);
    pages[0].disconnect();
    await h.open();
    assert.equal(h.natives.length, MAX_FRAME_SOCKETS + 1);
});
test("content cannot probe helper status; concurrent UI checks share one process", async (t) => {
    const h = setup(t),
        replies = [];
    h.browser.runtime.onMessage.emit(
        { type: HELPER_STATUS_REQUEST },
        content(),
        (r) => replies.push(r),
    );
    assert.equal(h.natives.length, 0);
    h.browser.runtime.onMessage.emit(
        { type: HELPER_STATUS_REQUEST },
        ui(),
        (r) => replies.push(r),
    );
    h.browser.runtime.onMessage.emit(
        { type: HELPER_STATUS_REQUEST },
        ui(),
        (r) => replies.push(r),
    );
    assert.equal(h.natives.length, 1);
    h.natives[0].onMessage.emit({
        type: "hello",
        version: "1.1.0",
        protocol: 2,
    });
    await tick();
    assert.equal(h.natives[0].disconnected, true);
    assert.equal(replies.length, 2);
    assert.ok(replies.every((x) => x.installed && x.protocol === 2));
});

/** The pages of the extension, as a message sender: only the settings, the popup, the install page and the install window may ask about the helper. */
const pageAt = (path, overrides = {}) => ({
    id: ID,
    url: "chrome-extension://" + ID + path,
    origin: "chrome-extension://" + ID,
    frameId: 0,
    ...overrides,
});

test("the install page, the install window, the popup and the settings page may ask whether the helper is installed; no other page may", async (t) => {
    const h = setup(t);
    const ask = async (sender) => {
        const before = h.natives.length;
        h.browser.runtime.onMessage.emit(
            { type: HELPER_STATUS_REQUEST },
            sender,
            () => {},
        );
        const started = h.natives.length - before;
        if (started > 0) {
            // The probe is shared: let the one that is running finish before the next sender asks.
            h.natives.at(-1).onMessage.emit({
                type: "hello",
                version: "1.2.0",
                protocol: 2,
            });
            await tick();
        }
        return started;
    };
    for (const path of [
        "/helper.html",
        "/prompt.html",
        "/popup.html",
        "/options.html",
    ]) {
        assert.equal(await ask(pageAt(path)), 1, path);
    }
    // The install window waits for the helper with this question: from its own window, with the request in its address.
    assert.equal(
        await ask(
            pageAt("/prompt.html?id=x", { tab: { id: 900, windowId: 5 } }),
        ),
        1,
    );
    for (const sender of [
        pageAt("/onboard.html"),
        pageAt("/player.html"),
        pageAt("/prompt.html", { frameId: 2 }),
        pageAt("/prompt.html", { id: "other" }),
        pageAt("/prompt.html", { origin: "https://evil.example" }),
        pageAt("/helper.html", { frameId: 2 }),
        pageAt("/helper.html", { id: "other" }),
        pageAt("/helper.html", { origin: "https://evil.example" }),
        content(),
    ]) {
        assert.equal(await ask(sender), 0, JSON.stringify(sender));
    }
});

/** A stand-in for the toolbar icon: remembers which tabs were marked. */
function badge() {
    const marked = [];
    return { marked, show: (tabId) => marked.push(tabId) };
}

test("a socket that fails because the helper is missing or is not the right one marks its tab, and no other failure does", async (t) => {
    const mark = badge();
    const h = setup(t, { badge: mark });
    // Chrome knows no such native messaging host.
    const missing = await h.open(content({ tab: { id: 7 } }));
    h.browser.runtime.lastError = {
        message: "Specified native messaging host not found.",
    };
    h.natives.at(-1).disconnect();
    h.browser.runtime.lastError = undefined;
    assert.ok(missing.sent.some((x) => x.code === "helper_missing"));
    assert.deepEqual(mark.marked, [7]);
    // connectNative itself refuses.
    const connectNative = h.browser.runtime.connectNative;
    h.browser.runtime.connectNative = () => {
        throw new Error("no native messaging");
    };
    const refused = await h.open(content({ tab: { id: 8 } }));
    h.browser.runtime.connectNative = connectNative;
    assert.ok(refused.sent.some((x) => x.code === "helper_missing"));
    assert.deepEqual(mark.marked, [7, 8]);
    // A helper of another protocol version.
    const old = await h.open(content({ tab: { id: 9 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.ok(old.sent.some((x) => x.code === "helper_incompatible"));
    assert.deepEqual(mark.marked, [7, 8, 9]);
    // Everything else leaves the icon alone: the server refused, the helper crashed after it said hello, the page left.
    const refusedByServer = await h.open(content({ tab: { id: 10 } }));
    const native = h.natives.at(-1);
    native.onMessage.emit({ type: "hello", version: "1.2.0", protocol: 2 });
    native.onMessage.emit({ type: "closed" });
    assert.ok(refusedByServer.sent.some((x) => x.code === "connect_failed"));
    const leaving = await h.open(content({ tab: { id: 11 } }));
    leaving.disconnect();
    assert.deepEqual(mark.marked, [7, 8, 9]);
});

test("a tab is marked once per failed socket, whichever frame asked, and the badge needs no browser support", async (t) => {
    const mark = badge();
    const h = setup(t, { badge: mark });
    for (const frameId of [0, 3]) {
        const page = await h.open(content({ tab: { id: 5 }, frameId }));
        h.natives
            .at(-1)
            .onMessage.emit({ type: "hello", version: "0.9.0", protocol: 1 });
        assert.ok(
            page.sent.some((x) => x.code === "helper_incompatible"),
            String(frameId),
        );
    }
    assert.deepEqual(mark.marked, [5, 5]);
});

test("without a badge dependency the browser's action API is used, and a browser without it is fine", async (t) => {
    const h = setup(t);
    const calls = [];
    h.browser.action = {
        setBadgeText: async (details) => calls.push(["text", details]),
        setBadgeBackgroundColor: async (details) =>
            calls.push(["color", details]),
    };
    const page = await h.open(content({ tab: { id: 4 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.ok(page.sent.some((x) => x.code === "helper_incompatible"));
    assert.deepEqual(calls, [
        ["text", { tabId: 4, text: "!" }],
        ["color", { tabId: 4, color: "#d93025" }],
    ]);
    // A tab that is already gone makes the browser refuse: nothing breaks.
    h.browser.action = {
        setBadgeText: async () => {
            throw new Error("No tab with id: 4");
        },
        setBadgeBackgroundColor: () => {
            throw new Error("No tab with id: 4");
        },
    };
    const gone = await h.open(content({ tab: { id: 4 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.ok(gone.sent.some((x) => x.code === "helper_incompatible"));
    // Firefox has no such API in this shape.
    delete h.browser.action;
    const other = await h.open(content({ tab: { id: 6 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.ok(other.sent.some((x) => x.code === "helper_incompatible"));
});

/** A stand-in for the "install the helper" window: remembers what it was asked. */
function helperWindow() {
    const calls = { shown: [], removed: [], gone: [], disposed: 0 };
    return {
        calls,
        show: async (request) => {
            calls.shown.push(request);
            return true;
        },
        view: () => undefined,
        continue: () => undefined,
        windowRemoved: (windowId) => calls.removed.push(windowId),
        tabGone: (tabId) => calls.gone.push(tabId),
        dispose: () => calls.disposed++,
    };
}

test("a socket that fails because the helper is missing or not the right one asks for the install window, with what the browser reported about the frame", async (t) => {
    const notice = helperWindow();
    const h = setup(t, { badge: badge(), helperPrompts: notice });
    const sender = content({
        tab: { id: 7, windowId: 70, url: "https://portal.example/page" },
        frameId: 3,
        documentId: "doc-9",
    });
    const missing = await h.open(sender);
    h.browser.runtime.lastError = {
        message: "Specified native messaging host not found.",
    };
    h.natives.at(-1).disconnect();
    h.browser.runtime.lastError = undefined;
    assert.ok(missing.sent.some((x) => x.code === "helper_missing"));
    const old = await h.open(content({ tab: { id: 8 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.0.0", protocol: 1 });
    assert.ok(old.sent.some((x) => x.code === "helper_incompatible"));
    assert.deepEqual(notice.calls.shown, [
        {
            problem: "missing",
            origin: ORIGIN,
            tabId: 7,
            frameId: 3,
            documentId: "doc-9",
            top: "https://portal.example",
            windowId: 70,
        },
        { problem: "incompatible", origin: ORIGIN, tabId: 8, frameId: 0 },
    ]);
});

test("no other failure asks for the install window", async (t) => {
    const notice = helperWindow();
    const h = setup(t, { badge: badge(), helperPrompts: notice });
    // The server refused.
    await h.open(content({ tab: { id: 10 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.2.0", protocol: 2 });
    h.natives.at(-1).onMessage.emit({ type: "closed" });
    // The helper crashed after it said hello.
    await h.open(content({ tab: { id: 11 } }));
    h.natives
        .at(-1)
        .onMessage.emit({ type: "hello", version: "1.2.0", protocol: 2 });
    h.browser.runtime.lastError = { message: "Native host has exited." };
    h.natives.at(-1).disconnect();
    h.browser.runtime.lastError = undefined;
    // The page left; the site is not allowed.
    const leaving = await h.open(content({ tab: { id: 12 } }));
    leaving.disconnect();
    await h.open(
        content({
            url: "https://evil.example/x",
            origin: "https://evil.example",
            tab: { id: 13 },
        }),
    );
    assert.deepEqual(notice.calls.shown, []);
});

test("a browser without native messaging gets no install window: there is no helper it could install", async (t) => {
    const notice = helperWindow();
    const h = setup(t, { badge: badge(), helperPrompts: notice });
    h.browser.runtime.connectNative = undefined;
    const page = await h.open(content({ tab: { id: 6 } }));
    assert.ok(page.sent.some((x) => x.code === "helper_missing"));
    assert.deepEqual(notice.calls.shown, []);
});

test("the install window is told about closed tabs and windows and a player that was turned off, and is closed with the bridge", async (t) => {
    const notice = helperWindow();
    const h = setup(t, { badge: badge(), helperPrompts: notice });
    h.browser.tabs.onRemoved.emit(5);
    h.browser.windows.onRemoved.emit(77);
    h.disable();
    assert.deepEqual(notice.calls.gone, [5]);
    assert.deepEqual(notice.calls.removed, [77]);
    assert.equal(notice.calls.disposed, 1);
});

test("the prompt page gets the install window's text when the question has none, and the question wins when it has", async (t) => {
    const notice = helperWindow();
    notice.view = (id, windowId) =>
        id === "notice" && windowId === 5
            ? { helper: "missing", origin: ORIGIN }
            : undefined;
    const prompts = {
        view: (id) =>
            id === "question" ? { origin: "https://asked.example" } : undefined,
        ask: async () => "dismissed",
        answer: async () => false,
        windowRemoved() {},
        tabGone() {},
        settingsChanged() {},
        dispose() {},
    };
    const h = setup(t, { badge: badge(), helperPrompts: notice, prompts });
    const promptPage = (windowId) => ({
        id: ID,
        url: "chrome-extension://" + ID + "/prompt.html?id=x",
        origin: "chrome-extension://" + ID,
        frameId: 0,
        tab: { id: 900, windowId },
    });
    const ask = (id, sender) => {
        let reply;
        const returned = h.browser.runtime.onMessage
            .emit({ type: "socket_prompt_get", id }, sender, (r) => (reply = r))
            .find((r) => r !== undefined);
        return { reply, returned };
    };
    assert.deepEqual(ask("notice", promptPage(5)).reply, {
        helper: "missing",
        origin: ORIGIN,
    });
    assert.equal(ask("notice", promptPage(6)).reply, null);
    assert.deepEqual(ask("question", promptPage(5)).reply, {
        origin: "https://asked.example",
    });
    assert.equal(ask("nothing", promptPage(5)).reply, null);
    // A web page, or a frame of the prompt page, is not the prompt page.
    assert.equal(ask("notice", content()).returned, undefined);
    assert.equal(
        ask("notice", { ...promptPage(5), frameId: 1 }).returned,
        undefined,
    );
});

// The "own address" exception (socket-lan.ts): a website served from a private address may connect back to it.
const LAN = "http://192.168.0.163",
    ULA = "http://[fd00::1]:8080",
    NAMED = "http://localhost:8080";
const lanSettings = {
    enabled: true,
    mode: "helper",
    proxyUrl: "",
    allowedOrigins: [ORIGIN, LAN, ULA, NAMED],
};
const servedFrom = (origin, overrides = {}) =>
    content({ url: origin + "/game/", origin, ...overrides });

/** Sends the page's request through a helper that says hello as `version`; returns the page, the helper and what the helper was asked to open. */
async function openThrough(h, sender, request, version = "1.4.0") {
    const before = h.natives.length;
    const p = port(sender);
    h.browser.runtime.onConnect.emit(p);
    p.onMessage.emit(request);
    await tick();
    assert.equal(h.natives.length, before + 1, "the helper was started");
    const n = h.natives.at(-1);
    n.onMessage.emit({ type: "hello", version, protocol: 2 });
    return { p, n, opened: n.sent.find((m) => m.type === "open") };
}
const errorCodes = (p) =>
    p.sent.filter((m) => m.type === "error").map((m) => m.code);

test("a website served from a private address gives the helper that address, from the browser's sender and never from the page", async (t) => {
    const h = setup(t);
    h.settings(lanSettings);
    for (const [sender, request, lanHost] of [
        [
            servedFrom(LAN),
            { type: "open", host: "192.168.0.163", port: 1863 },
            "192.168.0.163",
        ],
        [
            servedFrom(LAN),
            { type: "open", host: "public.example", port: 443 },
            "192.168.0.163",
        ],
        [
            servedFrom(ULA),
            { type: "open", host: "fd00::1", port: 843 },
            "fd00::1",
        ],
        // Whatever else the page puts in its request stays behind; the address is still the sender's.
        [
            servedFrom(LAN),
            {
                type: "open",
                host: "10.0.0.9",
                port: 80,
                lanHost: "10.0.0.9",
                allowPrivate: true,
            },
            "192.168.0.163",
        ],
    ]) {
        const { p, opened } = await openThrough(h, sender, request);
        assert.deepEqual(
            opened,
            { type: "open", host: request.host, port: request.port, lanHost },
            JSON.stringify(request),
        );
        p.disconnect();
    }
    // No exception for a public website, a website reached by a name, or a public frame in a page that is on the local network.
    for (const [sender, request] of [
        [content(), { type: "open", host: "192.168.0.163", port: 1863 }],
        [
            content(),
            { type: "open", host: "10.0.0.9", port: 80, lanHost: "10.0.0.9" },
        ],
        [
            servedFrom(NAMED),
            {
                type: "open",
                host: "192.168.0.163",
                port: 1863,
                lanHost: "192.168.0.163",
            },
        ],
        [
            content({ tab: { id: 1, url: LAN + "/" } }),
            { type: "open", host: "192.168.0.163", port: 1863 },
        ],
    ]) {
        const { p, opened } = await openThrough(h, sender, request);
        assert.deepEqual(
            opened,
            { type: "open", host: request.host, port: request.port },
            JSON.stringify(request),
        );
        p.disconnect();
    }
});

test("a helper from before 1.4.0 that refuses the website's own address asks for the new helper; every other refusal reaches the page", async (t) => {
    const mark = badge();
    const notice = helperWindow();
    const h = setup(t, { badge: mark, helperPrompts: notice });
    h.settings(lanSettings);
    const refused = async (sender, host, version, code = "blocked") => {
        const { p, n } = await openThrough(
            h,
            sender,
            { type: "open", host, port: 1863 },
            version,
        );
        n.onMessage.emit({ type: "error", code });
        assert.equal(p.disconnected, true);
        return errorCodes(p);
    };
    assert.deepEqual(
        await refused(
            servedFrom(LAN, { tab: { id: 7 } }),
            "192.168.0.163",
            "1.3.0",
        ),
        ["helper_incompatible"],
    );
    // Brackets and letter case do not hide the address.
    assert.deepEqual(
        await refused(
            servedFrom(ULA, { tab: { id: 8 } }),
            "[FD00::1]",
            "1.2.9",
        ),
        ["helper_incompatible"],
    );
    assert.deepEqual(mark.marked, [7, 8]);
    // The old helper says hello like the new one: the window has to wait for the version that knows the exception.
    assert.deepEqual(
        notice.calls.shown.map((x) => [
            x.problem,
            x.origin,
            x.tabId,
            x.minVersion,
        ]),
        [
            ["incompatible", LAN, 7, "1.4.0"],
            ["incompatible", ULA, 8, "1.4.0"],
        ],
    );
    // A helper that knows the exception refused for a reason of its own.
    assert.deepEqual(
        await refused(
            servedFrom(LAN, { tab: { id: 9 } }),
            "192.168.0.163",
            "1.4.0",
        ),
        ["blocked"],
    );
    assert.deepEqual(
        await refused(
            servedFrom(LAN, { tab: { id: 9 } }),
            "192.168.0.163",
            "1.10.0",
        ),
        ["blocked"],
    );
    // Other addresses a new helper refuses as well: another device, this computer, a name.
    for (const host of ["192.168.0.99", "127.0.0.1", "nas.local"]) {
        assert.deepEqual(
            await refused(servedFrom(LAN, { tab: { id: 10 } }), host, "1.3.0"),
            ["blocked"],
            host,
        );
    }
    // A public website has no exception for an old helper to lack; other failures of the own address are not about the version.
    assert.deepEqual(
        await refused(content({ tab: { id: 11 } }), "192.168.0.163", "1.3.0"),
        ["blocked"],
    );
    assert.deepEqual(
        await refused(
            servedFrom(LAN, { tab: { id: 12 } }),
            "192.168.0.163",
            "1.3.0",
            "refused",
        ),
        ["refused"],
    );
    // Only the answer to the open says that: a connection that is open already (no helper ends one with "blocked") does not.
    const { p, n } = await openThrough(
        h,
        servedFrom(LAN, { tab: { id: 13 } }),
        { type: "open", host: "192.168.0.163", port: 1863 },
        "1.3.0",
    );
    n.onMessage.emit({ type: "opened" });
    n.onMessage.emit({ type: "error", code: "blocked" });
    assert.deepEqual(errorCodes(p), ["blocked"]);
    assert.deepEqual(mark.marked, [7, 8]);
    assert.equal(notice.calls.shown.length, 2);
});

test("an old helper still connects a website on the local network to public servers", async (t) => {
    const mark = badge();
    const h = setup(t, { badge: mark, helperPrompts: helperWindow() });
    h.settings(lanSettings);
    const { p, n, opened } = await openThrough(
        h,
        servedFrom(LAN),
        { type: "open", host: "public.example", port: 443 },
        "1.3.0",
    );
    // Sent all the same: an old helper ignores what it does not know.
    assert.equal(opened.lanHost, "192.168.0.163");
    n.onMessage.emit({ type: "opened" });
    assert.deepEqual(p.sent, [{ type: "opened" }]);
    assert.equal(p.disconnected, false);
    assert.deepEqual(mark.marked, []);
});

// Timffle: one helper process per website origin (socket-bridge-link.ts, PROTOCOL.md §7).
const codes = (p) =>
    p.sent.filter((m) => m.type === "error").map((m) => m.code);
test("a helper that multiplexes serves every socket of the website from one process, each under its own sid", async (t) => {
    const h = setup(t);
    const p1 = await h.open();
    const n = h.natives[0];
    n.onMessage.emit(muxHello);
    assert.deepEqual(n.sent, [
        { type: "hello" },
        { type: "open", host: "public.example", port: 1234, sid: 1 },
    ]);
    n.onMessage.emit({ type: "opened", sid: 1 });
    assert.deepEqual(p1.sent, [{ type: "opened" }]);
    // The second socket, from another frame of the same website, needs no hello.
    const p2 = await h.open(content({ frameId: 3 }));
    assert.equal(h.natives.length, 1);
    assert.deepEqual(n.sent.at(-1), {
        type: "open",
        host: "public.example",
        port: 1234,
        sid: 2,
    });
    n.onMessage.emit({ type: "opened", sid: 2 });
    assert.deepEqual(p2.sent, [{ type: "opened" }]);
    // Requests carry the sid; replies reach the socket of their sid only.
    p1.onMessage.emit({ type: "send", data: "AQID" });
    assert.deepEqual(n.sent.at(-1), { type: "send", data: "AQID", sid: 1 });
    n.onMessage.emit({ type: "data", data: "BAUG", sid: 2 });
    assert.deepEqual(p2.sent.at(-1), { type: "data", data: "BAUG" });
    assert.equal(p1.sent.length, 1);
    p2.onMessage.emit({ type: "ack" });
    assert.deepEqual(n.sent.at(-1), { type: "ack", sid: 2 });
    n.onMessage.emit({ type: "sent", sid: 1 });
    assert.deepEqual(p1.sent.at(-1), { type: "sent" });
    assert.equal(p2.sent.length, 2);
    // Closing one leaves the other; a reply for the gone one is dropped.
    p1.onMessage.emit({ type: "close" });
    assert.deepEqual(n.sent.at(-1), { type: "close", sid: 1 });
    n.onMessage.emit({ type: "closed", sid: 1 });
    assert.deepEqual(p1.sent.at(-1), { type: "closed" });
    assert.equal(p1.disconnected, true);
    assert.equal(p2.disconnected, false);
    assert.equal(n.disconnected, false);
    n.onMessage.emit({ type: "sent", sid: 1 });
    assert.deepEqual(codes(p2), []);
    // A page that goes away has its connection closed on the shared process.
    p2.disconnect();
    assert.deepEqual(n.sent.at(-1), { type: "close", sid: 2 });
    assert.equal(n.disconnected, false);
    // The process stays for the next socket, which gets a new sid.
    const p3 = await h.open();
    assert.equal(h.natives.length, 1);
    assert.deepEqual(n.sent.at(-1), {
        type: "open",
        host: "public.example",
        port: 1234,
        sid: 3,
    });
    assert.deepEqual(codes(p3), []);
});
test("websites never share a helper process", async (t) => {
    const h = setup(t);
    const OTHER = "https://seer.61.com";
    h.settings({
        enabled: true,
        mode: "helper",
        proxyUrl: "",
        allowedOrigins: [ORIGIN, OTHER],
    });
    await h.open();
    h.natives[0].onMessage.emit(muxHello);
    await h.open(content({ url: OTHER + "/x", origin: OTHER, tab: { id: 2 } }));
    assert.equal(h.natives.length, 2);
    h.natives[1].onMessage.emit(muxHello);
    assert.deepEqual(h.natives[1].sent.at(-1), {
        type: "open",
        host: "public.example",
        port: 1234,
        sid: 1,
    });
});
test("the idle exit of a shared process is nobody's error; an open that crossed it is sent once more, to a new process", async (t) => {
    const h = setup(t);
    const p1 = await h.open();
    h.natives[0].onMessage.emit(muxHello);
    h.natives[0].onMessage.emit({ type: "opened", sid: 1 });
    p1.onMessage.emit({ type: "close" });
    h.natives[0].onMessage.emit({ type: "closed", sid: 1 });
    // 30 s later the helper exits by itself.
    h.natives[0].disconnect();
    assert.equal(h.natives.length, 1);
    // The next socket starts a new process; sids start again there.
    const p2 = await h.open();
    assert.equal(h.natives.length, 2);
    h.natives[1].onMessage.emit(muxHello);
    assert.deepEqual(h.natives[1].sent.at(-1).sid, 1);
    h.natives[1].onMessage.emit({ type: "opened", sid: 1 });
    // A socket whose open reaches a process that exits at that moment tries once more.
    const p3 = await h.open(content({ frameId: 2 }));
    assert.deepEqual(h.natives[1].sent.at(-1).sid, 2);
    h.natives[1].disconnect();
    assert.deepEqual(codes(p2), ["helper_failed"]);
    assert.deepEqual(codes(p3), []);
    assert.equal(h.natives.length, 3);
    assert.deepEqual(h.natives[2].sent, [{ type: "hello" }]);
    h.natives[2].onMessage.emit(muxHello);
    assert.deepEqual(h.natives[2].sent.at(-1).sid, 1);
    h.natives[2].onMessage.emit({ type: "opened", sid: 1 });
    assert.deepEqual(p3.sent, [{ type: "opened" }]);
    // Sockets that were answered are failed by a crash; one with its open on
    // the way tries once more, and once only: the new process dying with the
    // open unanswered is a failure.
    const p4 = await h.open(content({ frameId: 4 }));
    h.natives[2].disconnect();
    assert.deepEqual(codes(p3), ["helper_failed"]);
    assert.deepEqual(codes(p4), []);
    assert.equal(h.natives.length, 4);
    h.natives[3].onMessage.emit(muxHello);
    assert.deepEqual(h.natives[3].sent.at(-1).sid, 1);
    h.natives[3].disconnect();
    assert.deepEqual(codes(p4), ["helper_failed"]);
    assert.equal(h.natives.length, 4);
});
test("a reply without a sid from a shared process is a process-wide error that ends every socket", async (t) => {
    const h = setup(t);
    const p1 = await h.open();
    const p2 = await h.open(content({ frameId: 1 }));
    const n = h.natives[0];
    n.onMessage.emit(muxHello);
    n.onMessage.emit({ type: "opened", sid: 1 });
    n.onMessage.emit({ type: "opened", sid: 2 });
    n.onMessage.emit({ type: "error", code: "invalid" });
    n.onMessage.emit({ type: "closed" });
    assert.deepEqual(codes(p1), ["invalid"]);
    assert.deepEqual(codes(p2), ["invalid"]);
    assert.equal(n.disconnected, true);
    assert.equal(h.natives.length, 1);
    // An error for one sid ends that socket only.
    const p3 = await h.open();
    const p4 = await h.open(content({ frameId: 1 }));
    const m = h.natives[1];
    m.onMessage.emit(muxHello);
    m.onMessage.emit({ type: "opened", sid: 1 });
    m.onMessage.emit({ type: "error", code: "connect_failed", sid: 2 });
    m.onMessage.emit({ type: "closed", sid: 2 });
    assert.deepEqual(codes(p4), ["connect_failed"]);
    assert.deepEqual(codes(p3), []);
    assert.equal(m.disconnected, false);
    // The socket of an ended sid sends no close of its own.
    assert.equal(
        m.sent.some((x) => x.type === "close"),
        false,
    );
});
test("sockets that waited for the hello of a helper without mux each get a process of their own, as before", async (t) => {
    const h = setup(t);
    const pages = [
        await h.open(),
        await h.open(content({ frameId: 1 })),
        await h.open(content({ frameId: 2 })),
    ];
    assert.equal(h.natives.length, 1);
    h.natives[0].onMessage.emit(legacyHello);
    assert.equal(h.natives.length, 3);
    assert.deepEqual(h.natives[0].sent.at(-1), {
        type: "open",
        host: "public.example",
        port: 1234,
    });
    for (const n of h.natives.slice(1)) {
        assert.deepEqual(n.sent, [{ type: "hello" }]);
        n.onMessage.emit(legacyHello);
        assert.deepEqual(n.sent.at(-1), {
            type: "open",
            host: "public.example",
            port: 1234,
        });
    }
    for (const n of h.natives) {
        n.onMessage.emit({ type: "opened" });
    }
    assert.ok(pages.every((p) => p.sent.at(-1).type === "opened"));
    // Each socket's end is its own process's.
    pages[1].disconnect();
    assert.deepEqual(
        h.natives.map((n) => n.disconnected),
        [false, true, false],
    );
    // The next socket of the website starts a process again: nothing is shared.
    await h.open(content({ frameId: 1 }));
    assert.equal(h.natives.length, 4);
});
test("a socket that stops waiting for the hello leaves the queue, and a process nobody waits for is stopped", async (t) => {
    const h = setup(t);
    const p1 = await h.open();
    const p2 = await h.open(content({ frameId: 1 }));
    p1.disconnect();
    assert.equal(h.natives[0].disconnected, false);
    h.natives[0].onMessage.emit(muxHello);
    assert.deepEqual(
        h.natives[0].sent.slice(1).map((m) => m.sid),
        [1],
    );
    assert.deepEqual(codes(p2), []);
    const p3 = await h.open();
    // The process goes while p3's open is on its way: p3 tries once more, on a
    // new process, and stops waiting for its hello; that process is stopped.
    h.natives[0].disconnect();
    assert.deepEqual(codes(p2), ["helper_failed"]);
    assert.deepEqual(codes(p3), []);
    assert.equal(h.natives.length, 2);
    p3.disconnect();
    assert.equal(h.natives[1].disconnected, true);
    const p4 = await h.open();
    assert.equal(h.natives.length, 3);
    p4.disconnect();
    assert.equal(h.natives[2].disconnected, true);
    // Whatever the hello fails with, everyone waiting hears it.
    const p5 = await h.open();
    const p6 = await h.open(content({ frameId: 1 }));
    h.natives[3].onMessage.emit({
        type: "hello",
        version: "1.0.0",
        protocol: 1,
    });
    assert.deepEqual(codes(p5), ["helper_incompatible"]);
    assert.deepEqual(codes(p6), ["helper_incompatible"]);
    const p7 = await h.open();
    const p8 = await h.open(content({ frameId: 1 }));
    h.browser.runtime.lastError = {
        message: "Specified native messaging host not found.",
    };
    h.natives[4].disconnect();
    h.browser.runtime.lastError = undefined;
    assert.deepEqual(codes(p7), ["helper_missing"]);
    assert.deepEqual(codes(p8), ["helper_missing"]);
});

// "Continue" in the install window: the helper is there now, the game's tab is reloaded (src/socket-bridge-background.ts reloadGameTab).
const PORTAL = "https://portal.example";

/** The real manager of the install window, in a browser that opens numbered windows, and tabs the test describes. */
function continuing(t, tabs) {
    const host = {
        opened: [],
        closed: [],
        next: 700,
        async open(id, near) {
            this.opened.push({ id, near });
            return this.next++;
        },
        async close(windowId) {
            this.closed.push(windowId);
        },
    };
    const h = setup(t, {
        badge: badge(),
        helperPrompts: createHelperPromptManager(
            host,
            createToldDocuments(undefined),
        ),
    });
    const calls = { reload: [], active: [], focused: [] };
    const fail = { reload: false, update: false, focus: false };
    h.browser.tabs.get = async (tabId) => {
        const tab = tabs.get(tabId);
        if (!tab) {
            throw new Error("No tab with id: " + tabId);
        }
        return { id: tabId, ...tab };
    };
    h.browser.tabs.reload = async (tabId) => {
        if (fail.reload) {
            throw new Error("cannot reload");
        }
        calls.reload.push(tabId);
    };
    h.browser.tabs.update = async (tabId, change) => {
        if (fail.update) {
            throw new Error("No tab");
        }
        calls.active.push([tabId, change]);
    };
    h.browser.windows.update = async (windowId, change) => {
        if (fail.focus) {
            throw new Error("No window");
        }
        calls.focused.push([windowId, change]);
    };
    /** A socket of `sender` fails because the helper is missing; resolves when its window is open. */
    const missing = async (sender) => {
        const before = host.opened.length;
        await h.open(sender);
        h.browser.runtime.lastError = {
            message: "Specified native messaging host not found.",
        };
        h.natives.at(-1).disconnect();
        h.browser.runtime.lastError = undefined;
        for (let i = 0; i < 5 && host.opened.length === before; i++) {
            await tick();
        }
        assert.equal(
            host.opened.length,
            before + 1,
            "the install window opened",
        );
        await tick();
        return { id: host.opened.at(-1).id, windowId: host.next - 1 };
    };
    /** What the background does with a message: whether it took it, and its answer. */
    const send = async (message, sender) => {
        let reply = "no reply";
        const returned = h.browser.runtime.onMessage
            .emit(message, sender, (r) => (reply = r))
            .find((r) => r !== undefined);
        await tick();
        return { returned, reply };
    };
    const windowPage = (windowId, overrides = {}) => ({
        id: ID,
        url: "chrome-extension://" + ID + "/prompt.html?id=x",
        origin: "chrome-extension://" + ID,
        frameId: 0,
        tab: { id: 900, windowId },
        ...overrides,
    });
    return { h, host, calls, fail, missing, send, windowPage };
}
const gameTab = (overrides = {}) =>
    content({
        tab: { id: 7, windowId: 70, url: ORIGIN + "/game" },
        ...overrides,
    });

test("Continue reloads the game's tab, brings it to the front and closes the window", async (t) => {
    const tabs = new Map([
        [7, { url: ORIGIN + "/game?level=2#top", windowId: 70 }],
    ]);
    const c = continuing(t, tabs);
    const { id, windowId } = await c.missing(gameTab());
    const { returned, reply } = await c.send(
        { type: HELPER_CONTINUE_REQUEST, id },
        c.windowPage(windowId),
    );
    assert.equal(returned, true, "answered later");
    assert.equal(reply, true);
    assert.deepEqual(c.host.closed, [windowId]);
    assert.deepEqual(c.calls.reload, [7]);
    assert.deepEqual(c.calls.active, [[7, { active: true }]]);
    assert.deepEqual(c.calls.focused, [[70, { focused: true }]]);
});

test("Continue leaves a tab that went to another website, or was closed, alone; the window closes all the same", async (t) => {
    for (const [label, tab] of [
        ["another website", { url: "https://other.example/", windowId: 70 }],
        [
            "the same host on another port",
            { url: ORIGIN + ":8443/game", windowId: 70 },
        ],
        ["an address the extension may not read", { windowId: 70 }],
        ["a browser page", { url: "chrome://newtab/", windowId: 70 }],
        ["closed", undefined],
    ]) {
        await t.test(label, async (t) => {
            const c = continuing(t, new Map(tab ? [[7, tab]] : []));
            const { id, windowId } = await c.missing(gameTab());
            const { reply } = await c.send(
                { type: HELPER_CONTINUE_REQUEST, id },
                c.windowPage(windowId),
            );
            assert.equal(reply, false);
            assert.deepEqual(c.calls.reload, []);
            assert.deepEqual(c.calls.active, []);
            assert.deepEqual(c.host.closed, [windowId]);
        });
    }
});

test("a game frame embedded in another website's page reloads the tab while it still shows that page", async (t) => {
    const embedded = gameTab({
        frameId: 3,
        tab: { id: 7, windowId: 70, url: PORTAL + "/play" },
    });
    await t.test("still that page", async (t) => {
        const c = continuing(
            t,
            new Map([[7, { url: PORTAL + "/play?again", windowId: 70 }]]),
        );
        const { id, windowId } = await c.missing(embedded);
        assert.equal(
            (
                await c.send(
                    { type: HELPER_CONTINUE_REQUEST, id },
                    c.windowPage(windowId),
                )
            ).reply,
            true,
        );
        assert.deepEqual(c.calls.reload, [7]);
    });
    // The tab now shows the game's own site at the top: not the page the window was about.
    await t.test("the game's own site", async (t) => {
        const c = continuing(
            t,
            new Map([[7, { url: ORIGIN + "/game", windowId: 70 }]]),
        );
        const { id, windowId } = await c.missing(embedded);
        assert.equal(
            (
                await c.send(
                    { type: HELPER_CONTINUE_REQUEST, id },
                    c.windowPage(windowId),
                )
            ).reply,
            false,
        );
        assert.deepEqual(c.calls.reload, []);
        assert.deepEqual(c.host.closed, [windowId]);
    });
});

test("only the window's own page can continue, once; it names no tab, and nothing else is closed or reloaded", async (t) => {
    const c = continuing(
        t,
        new Map([
            [7, { url: ORIGIN + "/game", windowId: 70 }],
            [99, { url: ORIGIN + "/other", windowId: 70 }],
        ]),
    );
    const { id, windowId } = await c.missing(gameTab());
    // Not even looked at: a web page, another page of the extension, the window's page inside a frame.
    for (const sender of [
        content(),
        content({ tab: { id: 7, windowId } }),
        pageAt("/options.html", { tab: { id: 901, windowId } }),
        pageAt("/helper.html", { tab: { id: 901, windowId } }),
        c.windowPage(windowId, { frameId: 1 }),
        c.windowPage(windowId, { id: "other" }),
    ]) {
        assert.equal(
            (await c.send({ type: HELPER_CONTINUE_REQUEST, id }, sender))
                .returned,
            undefined,
            JSON.stringify(sender),
        );
    }
    // Refused: a window page of another window, or without one, and a request that is not one.
    for (const [message, sender] of [
        [{ type: HELPER_CONTINUE_REQUEST, id }, c.windowPage(windowId + 1)],
        [{ type: HELPER_CONTINUE_REQUEST, id }, c.windowPage(undefined)],
        [
            { type: HELPER_CONTINUE_REQUEST, id: "other" },
            c.windowPage(windowId),
        ],
        [{ type: HELPER_CONTINUE_REQUEST }, c.windowPage(windowId)],
        [{ type: HELPER_CONTINUE_REQUEST, id: 5 }, c.windowPage(windowId)],
    ]) {
        const { returned, reply } = await c.send(message, sender);
        assert.deepEqual(
            [returned, reply],
            [false, false],
            JSON.stringify([message, sender]),
        );
    }
    assert.deepEqual(c.host.closed, []);
    assert.deepEqual(c.calls.reload, []);
    // The right window: whatever tab the message names, it is the game's tab that is reloaded.
    assert.equal(
        (
            await c.send(
                { type: HELPER_CONTINUE_REQUEST, id, tabId: 99 },
                c.windowPage(windowId),
            )
        ).reply,
        true,
    );
    assert.deepEqual(c.calls.reload, [7]);
    // Once.
    assert.equal(
        (
            await c.send(
                { type: HELPER_CONTINUE_REQUEST, id },
                c.windowPage(windowId),
            )
        ).reply,
        false,
    );
    assert.deepEqual(c.calls.reload, [7]);
    assert.deepEqual(c.host.closed, [windowId]);
});

test("a window that went with its tab cannot continue any more", async (t) => {
    const c = continuing(
        t,
        new Map([[7, { url: ORIGIN + "/game", windowId: 70 }]]),
    );
    const { id, windowId } = await c.missing(gameTab());
    c.h.browser.tabs.onRemoved.emit(7);
    assert.deepEqual(c.host.closed, [windowId], "closed with its tab");
    assert.equal(
        (
            await c.send(
                { type: HELPER_CONTINUE_REQUEST, id },
                c.windowPage(windowId),
            )
        ).reply,
        false,
    );
    assert.deepEqual(c.calls.reload, []);
});

test("a reload the browser refuses is not reported as one; failing to bring the tab forward does not undo it", async (t) => {
    await t.test("reload refused", async (t) => {
        const c = continuing(
            t,
            new Map([[7, { url: ORIGIN + "/game", windowId: 70 }]]),
        );
        c.fail.reload = true;
        const { id, windowId } = await c.missing(gameTab());
        assert.equal(
            (
                await c.send(
                    { type: HELPER_CONTINUE_REQUEST, id },
                    c.windowPage(windowId),
                )
            ).reply,
            false,
        );
        assert.deepEqual(c.host.closed, [windowId]);
        assert.deepEqual(c.calls.active, []);
    });
    await t.test("tab and window cannot be brought forward", async (t) => {
        const c = continuing(
            t,
            new Map([[7, { url: ORIGIN + "/game", windowId: 70 }]]),
        );
        c.fail.update = true;
        c.fail.focus = true;
        const { id, windowId } = await c.missing(gameTab());
        assert.equal(
            (
                await c.send(
                    { type: HELPER_CONTINUE_REQUEST, id },
                    c.windowPage(windowId),
                )
            ).reply,
            true,
        );
        assert.deepEqual(c.calls.reload, [7]);
    });
});
