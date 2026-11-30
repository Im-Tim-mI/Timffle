import {
    enableBrowserOnOutdatedChromium,
    hasHostPermissionForActiveTab,
    openOptionsPage,
    openPlayerPage,
    setPageLanguage,
} from "./utils";
import type { Options } from "./common";
import { bindOptions } from "./common";
import { bindHelperNotice } from "./popup-helper";
import { bindSocketSection } from "./popup-socket";
import { interfaceLanguage, localizePage } from "./i18n";
import { buildInfo } from "ruffle-core";

// Timffle: pages built into this extension from outside the repository
// (build.ts, EXTENSION_EXTRA_DIR) list themselves in dist/extra-pages.json:
// [{"page": "dist/x.html", "label": {"en": "…", "zh_TW": "…"}, "width", "height"}].
// Each gets a button here that opens it in its own window for the current tab.
async function bindExtraPages(): Promise<void> {
    let pages: { page?: unknown; label?: unknown; width?: unknown; height?: unknown }[];
    try {
        const response = await fetch(browser.runtime.getURL("dist/extra-pages.json"));
        if (!response.ok) {
            return;
        }
        pages = (await response.json()) as typeof pages;
    } catch {
        return;
    }
    const container = document.getElementById("extra-buttons");
    if (!container || !Array.isArray(pages)) {
        return;
    }
    const language = browser.i18n.getUILanguage().replace("-", "_");
    for (const entry of pages) {
        if (typeof entry.page !== "string" || !/^dist\/[a-z0-9-]+\.html$/u.test(entry.page)) {
            continue;
        }
        const labels = (entry.label ?? {}) as Record<string, string>;
        const button = document.createElement("button");
        button.textContent = labels[language] ?? labels[interfaceLanguage()] ?? labels["en"] ?? entry.page;
        const page = entry.page;
        const width = typeof entry.width === "number" ? entry.width : 480;
        const height = typeof entry.height === "number" ? entry.height : 640;
        button.addEventListener("click", () => {
            const tab = activeTab?.id;
            const url = browser.runtime.getURL(page) + (tab !== undefined ? `?tab=${tab}` : "");
            browser.windows.create({ url, type: "popup", width, height });
        });
        container.appendChild(button);
    }
    if (container.childElementCount > 0) {
        container.classList.remove("hidden");
    }
}

let activeTab: chrome.tabs.Tab;
let savedOptions: Options;
let tabOptions: Options;
let tabOrigin: string | undefined;
/** The origin of the tab's own page (its top frame), when the browser hides the tab's address. */
let topFrameOrigin: string | undefined;

let statusIndicator: HTMLDivElement;
let statusText: HTMLSpanElement;
let reloadButton: HTMLButtonElement;

// prettier-ignore
const STATUS_COLORS = {
    "status_init": "gray",
    "status_message_init": "gray",
    "status_no_tabs": "red",
    "status_result_disabled": "gray",
    "status_result_error": "red",
    "status_result_optout": "gray",
    "status_result_protected": "gray",
    "status_result_running": "green",
    "status_result_running_protected": "green",
    "status_tabs_error": "red",
};

async function queryTabStatus(
    listener: (status: keyof typeof STATUS_COLORS) => void,
) {
    listener("status_init");

    let tabs;
    try {
        tabs = await browser.tabs.query({
            currentWindow: true,
            active: true,
        });

        if (tabs.length < 1) {
            listener("status_no_tabs");
            return;
        }

        if (tabs.length > 1) {
            throw new Error(
                `Got ${tabs.length} tabs in response to active tab query.`,
            );
        }
    } catch (_e) {
        listener("status_tabs_error");
        return;
    }

    activeTab = tabs[0]!;
    // FIXME: `activeTab.url` returns `undefined` on Chrome as it requires the `tabs`
    // permission, which we don't set in `manifest.json5` because of #11098.
    const url = activeTab.url ? new URL(activeTab.url) : null;
    if (
        url &&
        url.origin === window.location.origin &&
        url.pathname === "/player.html"
    ) {
        listener("status_result_running_protected");
        return;
    }

    listener("status_message_init");

    let response;
    try {
        response = await browser.tabs.sendMessage(activeTab.id!, {
            type: "ping",
        });
    } catch (_e) {
        // Try again after 0.2 seconds, Firefox takes some time to grant temporary
        // host permissions when the <all_urls> permission has not been granted.
        await new Promise((resolve) => setTimeout(resolve, 200));
        try {
            response = await browser.tabs.sendMessage(activeTab.id!, {
                type: "ping",
            });
        } catch (_e) {
            listener("status_result_protected");
            reloadButton.disabled = true;
            return;
        }
    }

    if (!response) {
        listener("status_result_error");
        return;
    }

    tabOptions = response.tabOptions;
    // The content script supplies the actual frame origin, even when Chrome
    // does not expose activeTab.url without the tabs permission.
    tabOrigin =
        typeof response.origin === "string" ? response.origin : undefined;
    if (!activeTab.url) {
        // Whichever frame answered first may belong to another website; the
        // socket section names "this site", which must be the page itself.
        try {
            const top = await browser.tabs.sendMessage(
                activeTab.id!,
                { type: "ping" },
                { frameId: 0 },
            );
            topFrameOrigin =
                typeof top?.origin === "string" ? top.origin : undefined;
        } catch (_e) {
            topFrameOrigin = undefined;
        }
    }

    if (response.loaded) {
        listener("status_result_running");
    } else if (tabOptions.ruffleEnable) {
        listener("status_result_optout");
    } else {
        listener("status_result_disabled");
    }

    optionsChanged();
}

/**
 * Should only be called on data type objects without any "cyclic members" to avoid infinite recursion.
 */
function deepEqual(x: unknown, y: unknown): boolean {
    if (
        typeof x === "object" &&
        typeof y === "object" &&
        x !== null &&
        y !== null
    ) {
        // Two non-null objects.

        for (const [key, value] of Object.entries(x)) {
            if (!deepEqual(value, y[key as keyof typeof y])) {
                return false;
            }
        }

        for (const [key, value] of Object.entries(y)) {
            if (!deepEqual(value, x[key as keyof typeof x])) {
                return false;
            }
        }

        return true;
    } else {
        // Not two non-null objects.

        return x === y;
    }
}

function optionsChanged() {
    if (!tabOptions || !savedOptions) {
        return;
    }

    const showReloadButton = tabOptions.showReloadButton;
    // Timffle: "Show frame rate" takes effect in the running players at once
    // (see content.ts "settings"), so it never asks for a reload.
    const live = (o: Options): Partial<Options> => {
        const { showFps: _showFps, ...rest } = o;
        return rest;
    };
    const notDifferent = deepEqual(live(savedOptions), live(tabOptions));
    reloadButton.disabled = notDifferent && !showReloadButton;
}

async function displayTabStatus() {
    await queryTabStatus((status) => {
        statusIndicator.style.setProperty("--color", STATUS_COLORS[status]);
        statusText.textContent = browser.i18n.getMessage(status);
    });
}

window.addEventListener("DOMContentLoaded", async () => {
    enableBrowserOnOutdatedChromium();
    setPageLanguage();
    localizePage();
    void bindExtraPages();
    const data = await browser.storage.sync.get({
        responseHeadersUnsupported: false,
    });
    if (data["responseHeadersUnsupported"]) {
        document
            .getElementById("swf_takeover")!
            .parentElement!.classList.add("hidden");
    }
    statusIndicator = document.getElementById(
        "status-indicator",
    ) as HTMLDivElement;
    statusText = document.getElementById("status-text") as HTMLSpanElement;

    const versionText = document.getElementById(
        "version-text",
    ) as HTMLDivElement;
    versionText.textContent = buildInfo.versionName;

    const optionsButton = document.getElementById(
        "options-button",
    ) as HTMLButtonElement;
    optionsButton.addEventListener("click", async () => {
        await openOptionsPage();
        window.close();
    });

    const playerButton = document.getElementById(
        "player-button",
    ) as HTMLButtonElement;
    playerButton.textContent = browser.i18n.getMessage("open_player_page");
    playerButton.addEventListener("click", async () => {
        await openPlayerPage();
        window.close();
    });

    reloadButton = document.getElementById(
        "reload-button",
    ) as HTMLButtonElement;
    reloadButton.textContent = browser.i18n.getMessage("action_reload");
    reloadButton.addEventListener("click", async () => {
        await browser.tabs.reload(activeTab.id!);
        window.close();
    });

    // Starts the helper for a moment to see whether it is there, so it runs
    // beside the rest of the popup's start-up instead of holding it up.
    void bindHelperNotice();

    await displayTabStatus();
    await bindOptions((options) => {
        savedOptions = options;
        optionsChanged();
    }, tabOrigin);
    await bindSocketSection({
        tab: activeTab,
        fallbackOrigin: topFrameOrigin,
    });
    const permissionsButton = document.getElementById(
        "permissions-button",
    ) as HTMLButtonElement;
    permissionsButton.textContent = browser.i18n.getMessage(
        "grant_single_site_permission",
    );
    const url = activeTab?.url ? new URL(activeTab.url) : null;
    if (
        url &&
        ["https:", "http:"].includes(url.protocol) &&
        !(await hasHostPermissionForActiveTab())
    ) {
        permissionsButton.classList.remove("hidden");
        permissionsButton.addEventListener("click", () => {
            browser.permissions.request({
                origins: [url.toString()],
            });
            window.close();
        });
    }
});
