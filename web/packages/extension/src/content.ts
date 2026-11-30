/**
 *
 * This code provides a content script message listener that proxies messages
 * into/from the main world.
 *
 * On older Firefox, it also pierces the extension sandbox by copying our code into the main world
 *
 */

import {
    enableBrowserOnOutdatedChromium,
    explicitOptions,
    loadOptions,
    getOptions,
} from "./utils";
import { isMessage } from "./messages";
import { upgradeInsecureFrames } from "./mixed-frames";
import { clearReloadFlag } from "./startup-options";
import {
    askSocketProxies,
    mergeSocketProxies,
    resolveSocketAccess,
} from "./socket-proxy";
import { startContentSocketBridge } from "./socket-bridge-content";
import { EXTRA_PAGE_PORT } from "./extra-sessions";

declare global {
    interface Navigator {
        // Only supported in Firefox, see https://developer.mozilla.org/en-US/docs/Mozilla/Add-ons/WebExtensions/Sharing_objects_with_page_scripts#accessing_page_script_objects_from_content_scripts
        wrappedJSObject?: Navigator;
    }
}

const pendingMessages: ({
    resolve(value: unknown): void;
    reject(reason?: unknown): void;
} | null)[] = [];

const ID = Math.floor(Math.random() * 100000000000);

/**
 * Send a message to the main world, where Ruffle runs.
 * @param {*} data - JSON-serializable data to send to main world.
 * @returns {Promise<*>} JSON-serializable response from main world.
 */
function sendMessageToPage(data: unknown): Promise<unknown> {
    const message = {
        to: "ruffle_page",
        index: pendingMessages.length,
        id: ID,
        data,
    };
    window.postMessage(message, "*");
    return new Promise((resolve, reject) => {
        pendingMessages.push({ resolve, reject });
    });
}

/**
 * Inject a raw script to the main world.
 * @param {string} src - Script to inject.
 */
function injectScriptRaw(src: string) {
    const script = document.createElement("script");
    script.textContent = src;
    (document.head || document.documentElement).append(script);
    script.remove();
}

/**
 * Inject a script by URL to the main world.
 * @param {string} url - Script URL to inject.
 */
// Timffle: a script of ours injected into the page world on an extension
// page's request (extra-sessions.ts), with a relay between it and the
// background: page → `window.postMessage({timffleExtra: "content", data})`,
// background → `{timffleExtra: "page", data}`. Top frame only.
let extraPort: chrome.runtime.Port | null = null;
function encodeBinaryFields(message: unknown): unknown {
    if (typeof message !== "object" || message === null) {
        return message;
    }
    const out: Record<string, unknown> = {};
    for (const [key, value] of Object.entries(message as Record<string, unknown>)) {
        if (value instanceof ArrayBuffer) {
            const bytes = new Uint8Array(value);
            let binary = "";
            for (let i = 0; i < bytes.length; i += 0x8000) {
                binary += String.fromCharCode.apply(
                    null,
                    bytes.subarray(i, i + 0x8000) as unknown as number[],
                );
            }
            out[key] = btoa(binary);
        } else {
            out[key] = value;
        }
    }
    return out;
}
function handleExtraInject(
    message: unknown,
    sendResponse: (response: unknown) => void,
): boolean {
    const request = message as { type?: unknown; script?: unknown };
    if (
        request?.type !== "extra_inject" ||
        typeof request.script !== "string" ||
        !/^[a-z0-9-]{1,40}$/u.test(request.script) ||
        window !== window.top
    ) {
        return false;
    }
    const script = request.script;
    (async () => {
        if (!extraPort) {
            const port = browser.runtime.connect({ name: EXTRA_PAGE_PORT });
            extraPort = port;
            port.onMessage.addListener((data: unknown) => {
                window.postMessage({ timffleExtra: "page", data }, "*");
            });
            port.onDisconnect.addListener(() => {
                if (extraPort === port) {
                    extraPort = null;
                }
                window.postMessage(
                    { timffleExtra: "page", data: { type: "ended" } },
                    "*",
                );
            });
            window.addEventListener("message", (event) => {
                if (
                    event.source !== window ||
                    event.data?.timffleExtra !== "content" ||
                    extraPort !== port
                ) {
                    return;
                }
                try {
                    // Extension messages are JSON: binary values travel as base64.
                    port.postMessage(encodeBinaryFields(event.data.data));
                } catch {
                    /* Gone. */
                }
            });
        }
        await injectScriptURL(browser.runtime.getURL(`dist/${script}.js`));
        sendResponse({ ok: true });
    })().catch(() => sendResponse({ ok: false }));
    return true;
}
browser.runtime.onMessage.addListener((message, _sender, sendResponse) =>
    handleExtraInject(message, sendResponse),
);

function injectScriptURL(url: string): Promise<void> {
    const script = document.createElement("script");
    const promise = new Promise<void>((resolve, reject) => {
        script.addEventListener("load", function () {
            resolve();
            this.remove();
        });
        script.addEventListener("error", (e) => reject(e));
    });
    script.charset = "utf-8";
    script.src = url;
    (document.head || document.documentElement).append(script);
    return promise;
}

/**
 * Check whether the current page (or one of its ancestors) is configured
 * to opt-out from Ruffle.
 * @returns {boolean} Whether the current page opts-out or not.
 */
function checkPageOptout(): boolean {
    if (document.documentElement.hasAttribute("data-ruffle-optout")) {
        return true;
    }
    try {
        if (
            window.top &&
            window.top.document &&
            window.top.document.documentElement &&
            window.top.document.documentElement.hasAttribute(
                "data-ruffle-optout",
            )
        ) {
            // In case the opting-out page uses iframes.
            return true;
        }
    } catch (e) {
        const message = e instanceof Error ? e.message : String(e);
        console.warn(`Unable to check top-level optout: ${message}`);
    }
    return false;
}

/**
 * @returns {boolean} Whether the current page is an XML document or not.
 */
function isXMLDocument(): boolean {
    // Based on https://developer.mozilla.org/en-US/docs/Web/API/Document/xmlVersion
    return document.createElement("foo").tagName !== "FOO";
}

(async () => {
    enableBrowserOnOutdatedChromium();
    // Use this frame's origin, never a requested SWF URL or the top-level site.
    const origin = window.location.origin;
    // One read of each storage area for this frame; the socket settings are
    // reused below for the bridge.
    const loaded = await loadOptions(origin);
    const options = clearReloadFlag(loaded.options);
    const explicit = explicitOptions(options);

    const pageOptout = checkPageOptout();
    const shouldLoad =
        !isXMLDocument() &&
        options.ruffleEnable &&
        (options.ignoreOptout || !pageOptout);

    browser.runtime.onMessage.addListener((message, _sender, sendResponse) => {
        if (shouldLoad) {
            sendMessageToPage(message).then((response) => {
                sendResponse({
                    loaded: true,
                    tabOptions: options,
                    origin,
                    optout: pageOptout,
                    data: response,
                });
            });
            return true;
        } else {
            sendResponse({
                loaded: false,
                tabOptions: options,
                origin,
                optout: pageOptout,
            });
            return false;
        }
    });

    if (!shouldLoad) {
        return;
    }

    // Frames an HTTPS page still embeds over HTTP were blocked; ask again
    // over HTTPS (mixed-frames.ts).
    upgradeInsecureFrames();

    // We must run the plugin polyfill before any flash detection scripts.
    // Unfortunately, this might still be too late for some websites (issue #969).
    // NOTE: The script code injected here is the compiled form of
    // plugin-polyfill.ts. It is injected by tools/inject_plugin_polyfill.ts
    // which just search-and-replaces for this particular string.
    // On browsers which support ExecutionWorld MAIN this will be done earlier.
    // Timffle: the polyfill's plugin array has an `install` method, a real
    // one does not (the plugin's file name now looks like a real Flash
    // Player's, so it cannot tell them apart).
    if (
        navigator.wrappedJSObject &&
        typeof (
            navigator.wrappedJSObject.plugins as PluginArray & {
                install?: unknown;
            }
        ).install !== "function"
    ) {
        injectScriptRaw("%PLUGIN_POLYFILL_SOURCE%");
        await injectScriptURL(browser.runtime.getURL("dist/ruffle.js"));
    }

    window.addEventListener("message", (event) => {
        // We only accept messages from ourselves.
        if (event.source !== window || !event.data) {
            return;
        }

        const { to, index, data, id } = event.data;
        if (to === "ruffle_content" && id === ID) {
            const request = index !== null ? pendingMessages[index] : null;
            if (request) {
                pendingMessages[index] = null;
                request.resolve(data);
            } else if (isMessage(data)) {
                switch (data.type) {
                    case "open_url_in_player":
                        browser.runtime.sendMessage({
                            type: "open_url_in_player",
                            url: data.url,
                        });
                        break;
                    case "cross_domain": {
                        // Timffle: the background judges the host's
                        // crossdomain.xml for this page (crossdomain.ts).
                        const { origin, seq } = data;
                        Promise.resolve(
                            browser.runtime.sendMessage({
                                type: "cross_domain",
                                origin,
                                seq,
                            }),
                        )
                            .then(
                                (reply) =>
                                    (reply as { allowed?: unknown })
                                        ?.allowed === true,
                                () => false,
                            )
                            .then((allowed) =>
                                window.postMessage(
                                    {
                                        to: "ruffle_page",
                                        index: null,
                                        id: ID,
                                        data: {
                                            type: "cross_domain_result",
                                            seq,
                                            allowed,
                                        },
                                    },
                                    "*",
                                ),
                            );
                        break;
                    }
                    default:
                    // Ignore unknown messages.
                }
            }
        }
    });

    // Sockets of allowed sites go to the native helper. The bridge is posted
    // before "load", so it is in place before Ruffle can open a socket.
    // A site that is neither allowed nor refused gets the helper URL too, so
    // that its first connection attempt reaches the background's question;
    // its page is only changed once a movie is about to load (see
    // socket-bridge-arm.ts).
    const proxySettings = loaded.proxySettings;
    const allowed =
        resolveSocketAccess(proxySettings, origin)?.mode === "helper";
    const asked = askSocketProxies(proxySettings, origin);
    if (allowed || asked.length) {
        startContentSocketBridge((port) =>
            window.postMessage(
                {
                    to: "ruffle_page",
                    index: null,
                    id: ID,
                    data: {
                        type: "socket_bridge",
                        ...(allowed ? {} : { lazy: true }),
                    },
                },
                "*",
                [port],
            ),
        );
    }

    await sendMessageToPage({
        type: "load",
        config: {
            ...explicit,
            ...(asked.length
                ? {
                      socketProxy: mergeSocketProxies(
                          explicit.socketProxy,
                          asked,
                      ),
                  }
                : {}),
            autoplay: options.autostart ? "on" : "auto",
            unmuteOverlay: options.autostart ? "hidden" : "visible",
            splashScreen: !options.autostart,
        },
        publicPath: browser.runtime.getURL("/dist/"),
    });

    // Timffle: the "Show frame rate" switch changes the running players at
    // once, no reload.
    browser.storage.onChanged.addListener((changes, namespace) => {
        if (namespace !== "sync" || !("showFps" in changes)) {
            return;
        }
        void getOptions(origin).then((current) => {
            void sendMessageToPage({
                type: "settings",
                showFps: current.showFps === true,
            });
        });
    });
})();
