/**
 * Timffle: sessions that join an extension page, the native helper and the
 * page of one tab. An extension page (popup, options, or a page built from
 * EXTENSION_EXTRA_DIR under dist/) opens a port named `extra-ui`, asks for a
 * session on a tab, and from then on the background only relays:
 *
 * - extension page ⇄ native helper: JSON as is;
 * - tab page ⇄ native helper: JSON as is (the content script already turns
 *   `ArrayBuffer` values into base64, extension messages being JSON; the
 *   helper gets base64 too), and a helper message carrying `to: "page"` goes
 *   to the tab page instead of the extension page.
 *
 * The tab page takes part through a script of ours injected into it on
 * request (`dist/<name>.js`, see content.ts), which talks to the content
 * script over `window.postMessage`. Nothing here knows what the messages mean;
 * the helper and the two scripts do. Only our own top-level pages may start a
 * session, and the helper decides what it accepts.
 *
 * The extension page may go away while the session lives on: its port closing
 * is reported to the helper as `ui_closed` (the helper decides whether to
 * carry on), and a later page can take the session over with
 * `{type: "attach", tab}`, which the helper hears as `ui_attached`. The
 * session ends when the helper or the tab page goes.
 */
import {
    NATIVE_HOST_NAME,
    bytesToBase64,
    isCompatibleHello,
    type HelperReply,
} from "./socket-bridge-protocol";
import { isExtensionUI } from "./socket-bridge-background";

export const EXTRA_UI_PORT = "extra-ui";
export const EXTRA_PAGE_PORT = "extra-page";
const HELLO_TIMEOUT_MS = 5000;

interface Session {
    ui: chrome.runtime.Port | null;
    native: chrome.runtime.Port | null;
    page: chrome.runtime.Port | null;
    tabId: number;
    pageQueue: unknown[];
}

const sessions = new Map<number, Session>(); // by tabId
const uiPages = ["/popup.html", "/options.html"];

function isExtraUI(sender: chrome.runtime.MessageSender | undefined): boolean {
    if (isExtensionUI(sender, uiPages)) {
        return true;
    }
    try {
        const url = new URL(sender?.url ?? "");
        return (
            sender?.id === browser.runtime.id &&
            (sender.frameId === undefined || sender.frameId === 0) &&
            url.origin === new URL(browser.runtime.getURL("/")).origin &&
            url.pathname.startsWith("/dist/") &&
            url.pathname.endsWith(".html")
        );
    } catch {
        return false;
    }
}

function post(port: chrome.runtime.Port | null, message: unknown): void {
    try {
        port?.postMessage(message);
    } catch {
        /* Gone. */
    }
}

/**
 * A page message with `ArrayBuffer` values becomes a helper message with base64
 * strings (the socket bridge's encoder, native where the browser has it). A
 * message without any is passed on as it is.
 */
export function forNative(message: unknown): unknown {
    if (typeof message !== "object" || message === null) {
        return message;
    }
    const entries = Object.entries(message as Record<string, unknown>);
    if (!entries.some(([, value]) => value instanceof ArrayBuffer)) {
        return message;
    }
    const out: Record<string, unknown> = {};
    for (const [key, value] of entries) {
        out[key] =
            value instanceof ArrayBuffer
                ? bytesToBase64(new Uint8Array(value))
                : value;
    }
    return out;
}

function endSession(session: Session, reason: string): void {
    sessions.delete(session.tabId);
    post(session.ui, { type: "ended", reason });
    post(session.page, { type: "ended", reason });
    try {
        session.native?.disconnect();
    } catch {
        /* Gone. */
    }
    try {
        session.page?.disconnect();
    } catch {
        /* Gone. */
    }
}

function startSession(ui: chrome.runtime.Port, tabId: number, script: string | undefined): void {
    if (sessions.has(tabId)) {
        post(ui, { type: "error", code: "busy" });
        return;
    }
    let native: chrome.runtime.Port;
    try {
        native = browser.runtime.connectNative(NATIVE_HOST_NAME);
    } catch {
        post(ui, { type: "error", code: "helper_missing" });
        return;
    }
    const session: Session = { ui, native, page: null, tabId, pageQueue: [] };
    sessions.set(tabId, session);
    let greeted = false;
    const helloTimer = setTimeout(() => {
        if (!greeted) {
            endSession(session, "helper_timeout");
        }
    }, HELLO_TIMEOUT_MS);
    native.onMessage.addListener((message: unknown) => {
        if (!greeted) {
            greeted = true;
            clearTimeout(helloTimer);
            const hello = message as HelperReply;
            if (hello?.type !== "hello" || !isCompatibleHello(hello)) {
                endSession(session, "helper_incompatible");
                return;
            }
            post(session.ui, { ...(message as object), type: "helper" });
            if (script) {
                browser.tabs.sendMessage(tabId, { type: "extra_inject", script }).catch(() => {
                    endSession(session, "no_page");
                });
            }
            return;
        }
        const target = (message as { to?: unknown })?.to === "page" ? "page" : "ui";
        if (target === "page") {
            if (session.page) {
                post(session.page, message);
            } else {
                session.pageQueue.push(message);
            }
        } else {
            post(session.ui, message);
        }
    });
    native.onDisconnect.addListener(() => {
        if (sessions.get(tabId) === session) {
            session.native = null;
            endSession(session, greeted ? "helper_closed" : "helper_missing");
        }
    });
    native.postMessage({ type: "hello" });
}

function onUiPort(ui: chrome.runtime.Port): void {
    if (!isExtraUI(ui.sender)) {
        try {
            ui.disconnect();
        } catch {
            /* Gone. */
        }
        return;
    }
    let session: Session | null = null;
    ui.onMessage.addListener((message: unknown) => {
        const request = message as { type?: unknown; tab?: unknown; script?: unknown };
        if (!session) {
            if (request?.type === "start" && typeof request.tab === "number") {
                startSession(ui, request.tab, typeof request.script === "string" ? request.script : undefined);
                session = sessions.get(request.tab) ?? null;
            } else if (request?.type === "attach" && typeof request.tab === "number") {
                session = attachSession(ui, request.tab);
            } else {
                post(ui, { type: "error", code: "not_started" });
            }
            return;
        }
        post(session.native, message);
    });
    ui.onDisconnect.addListener(() => {
        if (session && sessions.get(session.tabId) === session && session.ui === ui) {
            session.ui = null;
            post(session.native, { type: "ui_closed" });
        }
    });
}

function attachSession(ui: chrome.runtime.Port, tabId: number): Session | null {
    const session = sessions.get(tabId);
    if (!session || !session.native) {
        post(ui, { type: "error", code: "no_session" });
        return null;
    }
    if (session.ui) {
        post(ui, { type: "error", code: "busy" });
        return null;
    }
    session.ui = ui;
    post(ui, { type: "attached" });
    post(session.native, { type: "ui_attached" });
    return session;
}

function onPagePort(page: chrome.runtime.Port): void {
    const tabId = page.sender?.tab?.id;
    const session = tabId === undefined ? undefined : sessions.get(tabId);
    if (!session || page.sender?.frameId !== 0 || session.page) {
        try {
            page.disconnect();
        } catch {
            /* Gone. */
        }
        return;
    }
    session.page = page;
    for (const queued of session.pageQueue.splice(0)) {
        post(page, queued);
    }
    page.onMessage.addListener((message: unknown) => {
        post(session.native, forNative(message));
    });
    page.onDisconnect.addListener(() => {
        if (sessions.get(session.tabId) === session) {
            session.page = null;
            post(session.native, { type: "page_closed" });
        }
    });
}

export function registerExtraSessions(): void {
    browser.runtime.onConnect.addListener((port) => {
        if (port.name === EXTRA_UI_PORT) {
            onUiPort(port);
        } else if (port.name === EXTRA_PAGE_PORT) {
            onPagePort(port);
        }
    });
}
