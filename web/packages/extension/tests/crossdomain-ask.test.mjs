import test from "node:test";
import assert from "node:assert/strict";
import {
    createCrossDomainAsker,
    REFUSAL_TTL_MS,
} from "../src/crossdomain-ask.ts";

function harness(answer) {
    let clock = 1_000_000;
    const asked = [];
    const ask = createCrossDomainAsker(
        (origin) => {
            asked.push(origin);
            return Promise.resolve(answer(origin));
        },
        () => clock,
    );
    return { ask, asked, tick: (ms) => (clock += ms) };
}

test("an allowed host is asked once, for good", async () => {
    const h = harness(() => true);
    for (let i = 0; i < 20; i++) {
        assert.equal(await h.ask("http://cdn.example"), true);
    }
    h.tick(10 * REFUSAL_TTL_MS);
    assert.equal(await h.ask("http://cdn.example"), true);
    assert.deepEqual(h.asked, ["http://cdn.example"]);
});

test("a refused host is asked once per 60 s, not once per request", async () => {
    const h = harness(() => false);
    // 20 assets from a host with no crossdomain.xml, loaded back to back.
    const answers = await Promise.all(
        Array.from({ length: 20 }, () => h.ask("http://cdn.example")),
    );
    assert.deepEqual(answers, Array(20).fill(false));
    assert.equal(
        h.asked.length,
        1,
        "one round trip while the answer is pending",
    );
    // More assets after the answer arrived: still cached.
    assert.equal(await h.ask("http://cdn.example"), false);
    h.tick(REFUSAL_TTL_MS - 1);
    assert.equal(await h.ask("http://cdn.example"), false);
    assert.equal(h.asked.length, 1, "cached for the whole window");
    // The window is over: the host may have come back, ask again.
    h.tick(1);
    assert.equal(await h.ask("http://cdn.example"), false);
    assert.equal(h.asked.length, 2);
});

test("hosts are cached separately and a later yes replaces a no", async () => {
    let allow = false;
    const h = harness((origin) => origin === "http://ok.example" || allow);
    assert.equal(await h.ask("http://ok.example"), true);
    assert.equal(await h.ask("http://no.example"), false);
    assert.equal(await h.ask("http://no.example"), false);
    assert.deepEqual(h.asked, ["http://ok.example", "http://no.example"]);
    allow = true;
    h.tick(REFUSAL_TTL_MS);
    assert.equal(await h.ask("http://no.example"), true);
    assert.equal(await h.ask("http://no.example"), true);
    assert.equal(h.asked.length, 3);
});

test("a failed round trip counts as a refusal for the same window", async () => {
    let clock = 0;
    let calls = 0;
    const ask = createCrossDomainAsker(
        () => {
            calls++;
            return Promise.reject(new Error("no content script"));
        },
        () => clock,
    );
    await assert.rejects(ask("http://cdn.example"));
    await assert.rejects(ask("http://cdn.example"));
    assert.equal(calls, 1);
    clock = REFUSAL_TTL_MS;
    await assert.rejects(ask("http://cdn.example"));
    assert.equal(calls, 2);
});
