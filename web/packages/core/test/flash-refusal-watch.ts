import { strict as assert } from "assert";
import { JSDOM } from "jsdom";

// Timffle: the refusal watch (flash-identity.ts watchFlashRefusal) starts only
// once the page reads the plugin's version, looks at as few nodes as it can,
// and stops at the first user interaction.

const GLOBALS = [
    "window",
    "document",
    "navigator",
    "Node",
    "Element",
    "HTMLElement",
    "MutationObserver",
    "Event",
] as const;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Puts a jsdom window's globals in place and gives back the undo. */
function installGlobals(dom: JSDOM): () => void {
    const saved = new Map<string, PropertyDescriptor | undefined>();
    const g = globalThis as Record<string, unknown>;
    const w = dom.window as unknown as Record<string, unknown>;
    for (const key of GLOBALS) {
        saved.set(key, Object.getOwnPropertyDescriptor(g, key));
        Object.defineProperty(g, key, {
            value: w[key],
            configurable: true,
            writable: true,
        });
    }
    return () => {
        for (const [key, descriptor] of saved) {
            if (descriptor) {
                Object.defineProperty(g, key, descriptor);
            } else {
                Reflect.deleteProperty(g, key);
            }
        }
        dom.window.close();
    };
}

function churn(dom: JSDOM, n: number) {
    const doc = dom.window.document;
    for (let i = 0; i < n; i++) {
        const div = doc.createElement("div");
        div.innerHTML = "<span><b>x</b></span>";
        doc.body.appendChild(div);
        div.remove();
    }
}

describe("Flash refusal watch", function () {
    this.timeout(10000);
    let dom: JSDOM;
    let undo: () => void;
    let observers = 0;
    let disconnects = 0;
    let callbacks = 0;
    let identity: typeof import("../src/flash-identity");
    const hasBeenActive = false;

    before(async function () {
        dom = new JSDOM("<!doctype html><html><body></body></html>", {
            url: "https://example.com/",
        });
        const w = dom.window as unknown as Record<string, unknown>;
        // Count observers and callbacks.
        const Real = dom.window.MutationObserver;
        class Counting extends Real {
            constructor(cb: MutationCallback) {
                super((records, observer) => {
                    callbacks++;
                    cb(records, observer);
                });
            }
            override observe(target: Node, options?: MutationObserverInit) {
                observers++;
                super.observe(target, options);
            }
            override disconnect() {
                disconnects++;
                super.disconnect();
            }
        }
        w["MutationObserver"] = Counting;
        Object.defineProperty(dom.window.navigator, "userActivation", {
            get: () => ({ hasBeenActive }),
            configurable: true,
        });
        undo = installGlobals(dom);
        identity = await import("../src/flash-identity");
    });

    after(function () {
        undo();
    });

    it("does not observe the page before it reads the plugin's version", async function () {
        identity.watchFlashRefusal();
        churn(dom, 50);
        await sleep(20);
        assert.equal(observers, 0);
        assert.equal(callbacks, 0);
    });

    it("observes once the version is read, and only once", async function () {
        identity.notePluginVersionRead();
        identity.notePluginVersionRead();
        identity.watchFlashRefusal();
        assert.equal(observers, 1);
        churn(dom, 50);
        await sleep(20);
        assert.ok(callbacks > 0);
    });

    it("falls back to 34 when the page takes a movie out right away", async function () {
        const doc = dom.window.document;
        const box = doc.createElement("div");
        doc.body.appendChild(box);
        box.innerHTML =
            '<embed src="game.swf" type="application/x-shockwave-flash">';
        box.innerHTML = '<iframe src="upgrade.html"></iframe>';
        await sleep(700);
        assert.equal(
            dom.window.sessionStorage.getItem("timffle.flashVersion"),
            "34",
        );
        assert.equal(identity.currentFlashIdentity().major, 34);
        assert.equal(disconnects, 1);
        churn(dom, 50);
        await sleep(20);
        const after = callbacks;
        churn(dom, 50);
        await sleep(20);
        assert.equal(callbacks, after, "stopped for good");
    });
});

describe("Flash refusal watch, user interaction", function () {
    this.timeout(10000);
    let dom: JSDOM;
    let undo: () => void;
    let hasBeenActive = false;
    let identity: typeof import("../src/flash-identity");

    before(async function () {
        dom = new JSDOM("<!doctype html><html><body></body></html>", {
            url: "https://other.example/",
        });
        Object.defineProperty(dom.window.navigator, "userActivation", {
            get: () => ({ hasBeenActive }),
            configurable: true,
        });
        undo = installGlobals(dom);
        // A fresh module instance (module state is per page).
        identity = await import("../src/flash-identity.ts?interaction");
    });

    after(function () {
        undo();
    });

    it("stops at the first user interaction and never retries after it", async function () {
        identity.watchFlashRefusal();
        identity.notePluginVersionRead();
        hasBeenActive = true;
        dom.window.dispatchEvent(new dom.window.Event("pointerdown"));
        const doc = dom.window.document;
        const box = doc.createElement("div");
        doc.body.appendChild(box);
        box.innerHTML = '<embed src="game.swf">';
        box.innerHTML = "";
        await sleep(700);
        assert.equal(
            dom.window.sessionStorage.getItem("timffle.flashVersion"),
            null,
        );
        assert.equal(identity.currentFlashIdentity().major, 32);
    });
});
