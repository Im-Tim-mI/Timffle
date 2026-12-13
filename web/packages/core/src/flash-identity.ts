/**
 * Timffle: which Flash Player the page and the movies are told about.
 *
 * A page is first told about Flash Player 32 (the last global release). Some
 * websites refuse 32 (the global Flash Player stopped running in 2021) and
 * take their Flash content out of the page again; such a page is loaded once
 * more with Flash Player 34 (the last regional release). The choice lasts for
 * the tab's session of that origin (`sessionStorage`), so the page and every
 * script bundle of it (plugin polyfill, player) agree on it synchronously.
 */

export interface FlashIdentity {
    /** Major version, also used as the player version of the movies. */
    readonly major: number;
    /** `navigator.plugins["Shockwave Flash"].description`. */
    readonly description: string;
    /** `navigator.plugins["Shockwave Flash"].filename`, the same everywhere. */
    readonly filename: string;
}

export const FLASH_IDENTITY_FIRST: FlashIdentity = {
    major: 32,
    description: "Shockwave Flash 32.0 r0",
    filename: "pepflashplayer.dll",
};

export const FLASH_IDENTITY_FALLBACK: FlashIdentity = {
    major: 34,
    description: "Shockwave Flash 34.0 r0",
    filename: "pepflashplayer.dll",
};

const STORAGE_KEY = "timffle.flashVersion";

/** Flash content taken out this soon after it was put in is a refusal (ms). */
const REFUSAL_WINDOW_MS = 2000;
/** How long the page may take to put other Flash content in (ms). */
const REFUSAL_SETTLE_MS = 500;
/** Flash content that stays this long means the page accepted it (ms). */
const ACCEPTED_AFTER_MS = 5000;
/**
 * How long after the page last read the plugin's version a refusal is still
 * waited for (ms). A page refuses right after reading the version; one real
 * page writes its Flash content about 24 s after loading on a slow link, so
 * this is generous.
 */
const WATCH_AFTER_VERSION_READ_MS = 120_000;

/**
 * @returns The `sessionStorage` of this page, or null when it is unavailable.
 */
function storage(): Storage | null {
    try {
        return window.sessionStorage;
    } catch {
        return null;
    }
}

/**
 * @returns The identity this page is told about.
 */
export function currentFlashIdentity(): FlashIdentity {
    try {
        if (storage()?.getItem(STORAGE_KEY) === "34") {
            return FLASH_IDENTITY_FALLBACK;
        }
    } catch {
        // Storage refused: keep the first identity.
    }
    return FLASH_IDENTITY_FIRST;
}

/**
 * The version string movies see (`$version`, `Capabilities.version`).
 *
 * @param major Major version.
 * @returns For example `WIN 32,0,0,465`.
 */
export function flashVersionString(major: number): string {
    return `WIN ${major},0,0,465`;
}

let pluginVersionRead = false;

/**
 * Called when the page reads the plugin's version (its description).
 */
export function notePluginVersionRead(): void {
    pluginVersionRead = true;
    // Timffle: the page may refuse the version it just read; only now is it
    // worth watching the page for that.
    startRefusalWatch();
}

/**
 * @param element An element.
 * @returns Whether it is Flash content with a movie: a native embed/object of
 * a SWF, or a Ruffle player element made from one. An empty Flash object (a
 * detection probe) does not count.
 */
function isFlashMovieElement(element: Element): boolean {
    const tag = element.tagName.toUpperCase();
    if (
        tag !== "EMBED" &&
        tag !== "OBJECT" &&
        tag !== "RUFFLE-EMBED" &&
        tag !== "RUFFLE-OBJECT"
    ) {
        return false;
    }
    const url =
        element.getAttribute("src") ||
        element.getAttribute("data") ||
        element.querySelector("param[name='movie' i]")?.getAttribute("value") ||
        "";
    return /\.swf(?:[?#]|$)/i.test(url);
}

const MOVIE_TAGS = new Set([
    "EMBED",
    "OBJECT",
    "RUFFLE-EMBED",
    "RUFFLE-OBJECT",
]);

/**
 * @param node A node.
 * @returns The Flash movie elements it is or contains.
 */
function flashMovies(node: Node): Element[] {
    // Timffle: most mutations add text or plain elements without children;
    // decide on the node itself before asking the engine to query a subtree.
    if (!(node instanceof Element)) {
        return [];
    }
    const found =
        MOVIE_TAGS.has(node.tagName.toUpperCase()) && isFlashMovieElement(node)
            ? [node]
            : [];
    if (node.firstElementChild === null) {
        return found;
    }
    for (const element of node.querySelectorAll(
        "embed, object, ruffle-embed, ruffle-object",
    )) {
        if (isFlashMovieElement(element)) {
            found.push(element);
        }
    }
    return found;
}

/**
 * Whether a refusal seen now should load the page again: the page read the
 * plugin's version, took Flash content out right after putting it in, no
 * Flash content is left, nobody touched the page and it still has the first
 * identity.
 *
 * @param state What was seen.
 * @param state.versionRead The page read the plugin's version.
 * @param state.removedAfterMs How long the Flash content was in the page (ms).
 * @param state.flashLeft Flash content is still in the page.
 * @param state.userActive The user has interacted with the page.
 * @param state.major The page's current identity.
 * @returns Whether to switch to the fallback identity and reload.
 */
export function shouldRetryWithFallback(state: {
    versionRead: boolean;
    removedAfterMs: number;
    flashLeft: boolean;
    userActive: boolean;
    major: number;
}): boolean {
    return (
        state.versionRead &&
        state.removedAfterMs <= REFUSAL_WINDOW_MS &&
        !state.flashLeft &&
        !state.userActive &&
        state.major === FLASH_IDENTITY_FIRST.major
    );
}

let watchArmed = false;
let watchStopped = false;
let watcher: MutationObserver | null = null;
let watchDeadline: ReturnType<typeof setTimeout> | null = null;
const INTERACTION_EVENTS = ["pointerdown", "keydown"];

/** The first user interaction ends the watch; see `startRefusalWatch`. */
function interacted(): void {
    if (navigator.userActivation?.hasBeenActive) {
        stopRefusalWatch();
    }
}

/**
 * Arm the refusal watch for this page (plugin polyfill installed with the
 * first identity). The page is only watched from the moment it reads the
 * plugin's version, since a refusal needs that; see `startRefusalWatch`.
 *
 * Watch for the page taking its Flash content out again right after putting
 * it in (a website refusing this Flash Player version). Then remember the
 * fallback identity for this origin and load the page once more. Stops once
 * Flash content stayed in the page for a while.
 */
export function watchFlashRefusal(): void {
    if (
        watchArmed ||
        typeof MutationObserver === "undefined" ||
        currentFlashIdentity().major !== FLASH_IDENTITY_FIRST.major
    ) {
        return;
    }
    watchArmed = true;
    if (pluginVersionRead) {
        startRefusalWatch();
    }
}

/**
 * Stop watching for good: nothing that could still happen would make the page
 * load again (Flash content accepted, the user touched the page, the page
 * stopped reading the version long ago, or the page is being loaded again).
 */
function stopRefusalWatch(): void {
    watchStopped = true;
    watcher?.disconnect();
    watcher = null;
    for (const type of INTERACTION_EVENTS) {
        window.removeEventListener(type, interacted, { capture: true });
    }
    if (watchDeadline !== null) {
        clearTimeout(watchDeadline);
        watchDeadline = null;
    }
}

/**
 * Start (or keep) watching the page for a refusal; called on every read of
 * the plugin's version. Each read gives the page another
 * `WATCH_AFTER_VERSION_READ_MS` to refuse. A user interaction ends the watch,
 * as `shouldRetryWithFallback` never retries after one.
 */
function startRefusalWatch(): void {
    if (!watchArmed || watchStopped) {
        return;
    }
    if (watchDeadline !== null) {
        clearTimeout(watchDeadline);
    }
    watchDeadline = setTimeout(stopRefusalWatch, WATCH_AFTER_VERSION_READ_MS);
    if (watcher !== null) {
        return;
    }
    const addedAt = new WeakMap<Element, number>();
    // How many movies `addedAt` knows; removed nodes are only looked at while
    // there is one (the WeakMap cannot say).
    let tracked = 0;
    let refusedAfterMs: number | null = null;
    let pending = false;
    const observer = new MutationObserver((records) => {
        const now = performance.now();
        // Records are in order, so content added and removed in the same
        // task is seen as added first.
        for (const record of records) {
            if (record.type !== "childList") {
                continue;
            }
            for (const node of record.addedNodes) {
                for (const movie of flashMovies(node)) {
                    if (!addedAt.has(movie)) {
                        addedAt.set(movie, now);
                        tracked++;
                        setTimeout(() => {
                            if (movie.isConnected) {
                                stopRefusalWatch();
                            }
                        }, ACCEPTED_AFTER_MS);
                    }
                }
            }
            if (tracked === 0) {
                continue;
            }
            for (const node of record.removedNodes) {
                for (const movie of flashMovies(node)) {
                    const at = addedAt.get(movie);
                    if (at !== undefined) {
                        const after = now - at;
                        refusedAfterMs =
                            refusedAfterMs === null
                                ? after
                                : Math.min(refusedAfterMs, after);
                    }
                }
            }
        }
        if (refusedAfterMs === null || pending) {
            return;
        }
        pending = true;
        setTimeout(() => {
            pending = false;
            const removedAfterMs = refusedAfterMs ?? Infinity;
            refusedAfterMs = null;
            const retry = shouldRetryWithFallback({
                versionRead: pluginVersionRead,
                removedAfterMs,
                flashLeft: flashMovies(document.documentElement).length > 0,
                userActive: !!navigator.userActivation?.hasBeenActive,
                major: currentFlashIdentity().major,
            });
            if (!retry) {
                return;
            }
            try {
                storage()?.setItem(STORAGE_KEY, "34");
            } catch {
                // Handled below.
            }
            // Reload only when the choice sticks, else it would loop.
            if (
                currentFlashIdentity().major !== FLASH_IDENTITY_FALLBACK.major
            ) {
                return;
            }
            stopRefusalWatch();
            console.info(
                "Timffle: this page refused Flash Player 32; loading it again as Flash Player 34.",
            );
            window.location.reload();
        }, REFUSAL_SETTLE_MS);
    });
    watcher = observer;
    observer.observe(document, { childList: true, subtree: true });
    // A page the user has touched is never loaded again (see
    // shouldRetryWithFallback), so the first interaction ends the watch.
    for (const type of INTERACTION_EVENTS) {
        window.addEventListener(type, interacted, {
            capture: true,
            passive: true,
        });
    }
}
