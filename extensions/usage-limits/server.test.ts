import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import type { Action, Host, ResolveModelAuth } from "../../server/sdk.ts";
import { isRecord } from "../../shared/guards.ts";
import { testHost } from "../../test/fixtures/host.ts";
import { providers as providersRef, readerFor, type ProviderUsage } from "./refs.ts";
import { actions } from "./server.ts";
import { createKeeper } from "./server/keeper.ts";
import {
    anthropicPlan,
    collect,
    readCodex,
    resetGrants,
    spendAnthropicReset,
    readKiro,
    toMs,
    type Fetch,
} from "./server/readers.ts";
import { readSettings } from "./server/settings.ts";

const signal = new AbortController().signal;

function json(body: unknown, status = 200): Response {
    return new Response(JSON.stringify(body), { status });
}

const auth =
    (tokens: Record<string, string>): ResolveModelAuth =>
    // oxlint-disable-next-line typescript/require-await -- the real one is async
    async (provider) => {
        const token = tokens[provider];

        return token === undefined ? undefined : { apiKey: token, headers: {} };
    };

void test("readerFor maps Pi's provider ids", () => {
    assert.equal(readerFor("anthropic/claude-opus"), "anthropic");
    assert.equal(readerFor("openai/gpt-5"), "codex");
    assert.equal(readerFor("openai-codex/gpt-5"), "codex");
    assert.equal(readerFor("opencode-go/glm"), "opencode-go");
    assert.equal(readerFor("cursor/x"), null);
    assert.equal(readerFor(null), null);
});

void test("toMs reads ISO strings, epoch seconds and milliseconds", () => {
    assert.equal(toMs("2026-01-01T00:00:00.000Z"), Date.UTC(2026, 0, 1));
    assert.equal(toMs(1_700_000_000), 1_700_000_000_000);
    assert.equal(toMs(1_700_000_000_000), 1_700_000_000_000);
    assert.equal(toMs(undefined), null);
    assert.equal(toMs("nonsense"), null);
});

void test("collect reads Anthropic and OpenCode Go, marks the session window, skips API keys", async () => {
    const seen: string[] = [];
    const fetch: Fetch = (input, init) => {
        const url = input instanceof Request ? input.url : input.toString();

        seen.push(url);
        assert.equal(init?.redirect, "error");

        if (url.includes("oauth/profile")) {
            return Promise.resolve(
                json({
                    organization: {
                        organization_type: "claude_max",
                        rate_limit_tier: "default_claude_max_5x",
                    },
                }),
            );
        }

        return Promise.resolve(
            url.includes("anthropic")
                ? json({
                      five_hour: { utilization: 42, resets_at: "2026-01-01T05:00:00Z" },
                      seven_day: { utilization: 10, resets_at: null },
                      seven_day_opus: null,
                  })
                : json({
                      usage: {
                          rolling: { percent: 3, resetsAt: "2026-01-01T05:00:00Z" },
                          weekly: { percent: 4 },
                      },
                  }),
        );
    };
    const home = await mkdtemp(join(tmpdir(), "usage-"));
    const result = await collect(
        auth({ anthropic: "sk-ant-oat-x", "opencode-go": "key" }),
        fetch,
        signal,
        { codexHome: home, kiro: noKiro },
    );

    assert.deepEqual(
        result.map((each) => [each.id, each.buckets.map((b) => [b.label, b.session, b.pct])]),
        [
            [
                "anthropic",
                [
                    ["5 hours", true, 42],
                    ["7 days", false, 10],
                ],
            ],
            [
                "opencode-go",
                [
                    ["5 hours", true, 3],
                    ["7 days", false, 4],
                ],
            ],
        ],
    );
    assert.equal(result[0]?.name, "Anthropic (Max 5x)");
    assert.deepEqual(result[0]?.resets, []);
    assert.ok(seen.some((url) => url.includes("oauth/usage?cedar_ember=1")));

    seen.length = 0;
    const apiKey = await collect(auth({ anthropic: "sk-ant-api-x" }), fetch, signal, {
        codexHome: home,
        kiro: noKiro,
    });

    assert.deepEqual(apiKey, []);
    assert.deepEqual(seen, []);
});

void test("a failing provider becomes an error row without leaking the token", async () => {
    const fetch: Fetch = () => Promise.resolve(json({ secret: "sk-ant-oat-x" }, 500));
    const home = await mkdtemp(join(tmpdir(), "usage-"));
    const result = await collect(auth({ anthropic: "sk-ant-oat-x" }), fetch, signal, {
        codexHome: home,
        kiro: noKiro,
    });

    assert.deepEqual(result, [
        { id: "anthropic", name: "Anthropic", buckets: [], error: "HTTP 500" },
    ]);
});

void test("anthropicPlan names the plan and drops what it cannot read", () => {
    const org = (organization: unknown) => anthropicPlan({ organization });

    assert.equal(
        org({ organization_type: "claude_max", rate_limit_tier: "default_claude_max_20x" }),
        "Max 20x",
    );
    assert.equal(
        org({ organization_type: "claude_pro", rate_limit_tier: "default_claude_ai" }),
        "Pro",
    );
    assert.equal(org({ organization_type: null }), undefined);
    assert.equal(org(undefined), undefined);
});

void test("resetGrants reads the grants and drops a malformed one", () => {
    assert.deepEqual(
        resetGrants({
            grants: [
                {
                    id: "full-reset-2611",
                    label: "One full limit reset",
                    resets_total: 1,
                    resets_left: 0,
                    ends_at: "2026-12-10T22:00:00+00:00",
                    usable_now: true,
                    paused: false,
                    unavailable_reason: null,
                },
                {
                    id: "paused",
                    label: "Paused",
                    resets_total: 2,
                    resets_left: 2,
                    usable_now: true,
                    paused: true,
                    unavailable_reason: "cooldown",
                },
                { id: "broken" },
            ],
        }),
        [
            {
                id: "full-reset-2611",
                label: "One full limit reset",
                left: 0,
                total: 1,
                endsAt: Date.UTC(2026, 11, 10, 22),
                usable: true,
                reason: null,
            },
            {
                id: "paused",
                label: "Paused",
                left: 2,
                total: 2,
                endsAt: null,
                usable: false,
                reason: "cooldown",
            },
        ],
    );
    assert.deepEqual(resetGrants(null), []);
});

void test("spendAnthropicReset claims the grant for the profile's organization", async () => {
    const org = "0f8c2a5e-1b2c-4d3e-8f9a-0b1c2d3e4f5a";
    const posts: { url: string; body: unknown }[] = [];
    let answer: unknown = { result: "reset", resets_left: 0 };
    const fetch: Fetch = (input, init) => {
        const url = input instanceof Request ? input.url : input.toString();

        if (init?.method === "POST") {
            posts.push({ url, body: typeof init.body === "string" ? JSON.parse(init.body) : null });

            return Promise.resolve(json(answer));
        }

        return Promise.resolve(json({ organization: { uuid: org } }));
    };
    const spend = () =>
        spendAnthropicReset(auth({ anthropic: "sk-ant-oat-x" }), fetch, signal, "full-reset-2611");

    await spend();
    assert.equal(
        posts[0]?.url,
        `https://api.anthropic.com/api/organizations/${org}/reset_rate_limits`,
    );
    const body = posts[0]?.body;

    assert.ok(isRecord(body));
    assert.equal(body["program"], "cedar_ember");
    assert.equal(body["grant_id"], "full-reset-2611");
    assert.match(String(body["request_id"]), /^[\w-]{1,64}$/);

    answer = { result: "already_used" };
    await assert.rejects(spend(), /Not reset: already_used/);
    await assert.rejects(
        spendAnthropicReset(auth({ anthropic: "sk-ant-api-x" }), fetch, signal, "x"),
        /not signed in with a subscription/,
    );
});

void test("spendReset refuses an id that is not a grant id", async () => {
    const dir = await mkdtemp(join(tmpdir(), "usage-"));
    const { spendReset } = actions(
        testHost({ name: "usage-limits", dataDir: dir, resolveModelAuth: auth({}) }),
    );

    assert.ok(spendReset);
    await assert.rejects(
        Promise.resolve(spendReset({ args: { id: "../x" }, session: null })),
        /args must be/,
    );
});

const noKiro = () => Promise.resolve(undefined);

void test("Kiro credits come from kiro-cli's usage answer and are absent without kiro-cli", async () => {
    // What `_kiro/account/getUsage` returned on kiro-cli 3.13.
    const answer = {
        success: true,
        message: "Plan: KIRO PRO MAX | 1 usage breakdowns",
        data: {
            planName: "KIRO PRO MAX",
            billingCycleReset: "2027-01-01",
            usageBreakdowns: [
                {
                    displayName: "Credits",
                    used: 887.5,
                    limit: 5000,
                    percentage: 17,
                    hasLimit: true,
                },
            ],
        },
    };
    const result = await readKiro(signal, () => Promise.resolve(answer));

    assert.deepEqual(result, {
        id: "kiro",
        name: "Kiro (KIRO PRO MAX)",
        buckets: [
            { label: "Credits", session: true, pct: 17.75, resetsAt: Date.parse("2027-01-01") },
        ],
    });
    // What `kiro-cli chat --no-interactive /usage` printed before 3.0.
    const report =
        "\u001b[1mEstimated Usage\u001b[0m | resets on 2026-11-01 | KIRO PRO\nCredits (212.99 of 5000 covered in plan)\n ████ 4.26%\n";

    assert.deepEqual(await readKiro(signal, () => Promise.resolve(report)), {
        id: "kiro",
        name: "Kiro (KIRO PRO)",
        buckets: [
            { label: "Credits", session: true, pct: 4.26, resetsAt: Date.parse("2026-11-01") },
        ],
    });
    assert.equal(await readKiro(signal, () => Promise.resolve(undefined)), undefined);
    await assert.rejects(
        readKiro(signal, () => Promise.resolve("garbage")),
        /Unexpected/,
    );
    await assert.rejects(
        readKiro(signal, () => Promise.resolve(42)),
        /Unexpected/,
    );
    await assert.rejects(
        readKiro(signal, () => Promise.resolve({ success: false, message: "Not signed in" })),
        /Not signed in/,
    );
    assert.equal(readerFor("kiro-acp/claude-sonnet"), "kiro");
});

void test("Codex uses the Codex CLI sign-in and is absent without one", async () => {
    const home = await mkdtemp(join(tmpdir(), "usage-"));
    let headers: HeadersInit | undefined;
    const fetch: Fetch = (_input, init) => {
        headers = init?.headers;

        return Promise.resolve(
            json({
                plan_type: "plus",
                rate_limit: {
                    primary_window: { used_percent: 20, reset_at: 1_800_000_000 },
                    secondary_window: { used_percent: 5, reset_at: 1_800_100_000 },
                },
            }),
        );
    };

    assert.equal(await readCodex(fetch, signal, home), undefined);

    await writeFile(
        join(home, "auth.json"),
        JSON.stringify({ tokens: { access_token: "a", account_id: "b" } }),
    );

    const usage = await readCodex(fetch, signal, home);

    assert.equal(usage?.name, "OpenAI Codex (plus)");
    assert.deepEqual(
        usage?.buckets.map((b) => [b.label, b.session, b.pct]),
        [
            ["5 hours", true, 20],
            ["7 days", false, 5],
        ],
    );
    assert.deepEqual(headers, { authorization: "Bearer a", "chatgpt-account-id": "b" });
});

void test("a hidden provider is not asked", async () => {
    const seen: string[] = [];
    const fetch: Fetch = (input) => {
        seen.push(input instanceof Request ? input.url : input.toString());

        return Promise.resolve(json({ usage: { rolling: { percent: 1 } } }));
    };
    const home = await mkdtemp(join(tmpdir(), "usage-"));
    const result = await collect(
        auth({ anthropic: "sk-ant-oat-x", "opencode-go": "key" }),
        fetch,
        signal,
        { codexHome: home, kiro: noKiro, hidden: ["anthropic", "codex"] },
    );

    assert.deepEqual(
        result.map((each) => each.id),
        ["opencode-go"],
    );
    assert.equal(seen.length, 1);
    assert.match(seen[0] ?? "", /opencode/);
});

void test("settings: missing or broken file shows everything; actions validate and persist", async () => {
    const dir = await mkdtemp(join(tmpdir(), "usage-"));

    assert.deepEqual(await readSettings(dir), { hidden: [] });

    await writeFile(join(dir, "usage-limits.json"), "{ not json");

    assert.deepEqual(await readSettings(dir), { hidden: [] });

    const host: Host = testHost({
        name: "usage-limits",
        dataDir: dir,
        resolveModelAuth: auth({}),
    });
    const { setShown, settings } = actions(host);
    const call = async (action: typeof setShown | undefined, args: unknown) =>
        await action?.({ args, session: null });

    await assert.rejects(call(setShown, { id: "nope", shown: false }), /args must be/);
    await assert.rejects(call(setShown, { id: "codex" }), /args must be/);

    // Quick toggles in a row must not lose one.
    await Promise.all([
        call(setShown, { id: "codex", shown: false }),
        call(setShown, { id: "anthropic", shown: false }),
    ]);

    assert.deepEqual(await call(settings, undefined), { hidden: ["codex", "anthropic"] });
    assert.deepEqual(await call(setShown, { id: "codex", shown: true }), {
        hidden: ["anthropic"],
    });
    assert.deepEqual(await readSettings(dir), { hidden: ["anthropic"] });
});

void test("a toggle while a reading runs keeps its answer out of the cache", async () => {
    const dir = await mkdtemp(join(tmpdir(), "usage-"));
    // Only Anthropic is asked: the other readers read the CLI sign-ins and the home folder.
    await writeFile(join(dir, "usage-limits.json"), JSON.stringify({ hidden: ["codex", "kiro"] }));

    let started: () => void = () => undefined;
    let release: () => void = () => undefined;
    const entered = new Promise<void>((resolve) => {
        started = resolve;
    });
    const held = new Promise<void>((resolve) => {
        release = resolve;
    });
    const original = globalThis.fetch;

    globalThis.fetch = () => {
        started();

        return held.then(() => json({ five_hour: { utilization: 42, resets_at: null } }));
    };

    const host: Host = testHost({
        name: "usage-limits",
        dataDir: dir,
        resolveModelAuth: auth({ anthropic: "sk-ant-oat-x" }),
    });

    const call = async (action: Action | undefined, args: unknown): Promise<unknown> => {
        assert.ok(action);

        return await Promise.resolve(action({ args, session: null }));
    };

    try {
        const { providers, setShown } = actions(host);

        // The reading starts with Anthropic shown, and answers after the toggle.
        const first = call(providers, undefined);

        await entered;
        await call(setShown, { id: "anthropic", shown: false });
        release();

        assert.deepEqual(
            providersRef.parse(await first).providers.map((each) => each.id),
            ["anthropic"],
            "the reading that was already running is the one it started",
        );
        assert.deepEqual(
            providersRef.parse(await call(providers, undefined)).providers.map((each) => each.id),
            [],
            "the provider the toggle hid is gone on the next read",
        );
    } finally {
        globalThis.fetch = original;
        await rm(dir, { recursive: true, force: true });
    }
});

void test("a rate-limited provider keeps its last reading and is left alone for a while", async () => {
    let time = 0;
    const keep = createKeeper(() => time);
    const reading = (pct: number): ProviderUsage => ({
        id: "anthropic",
        name: "Anthropic",
        buckets: [{ label: "5 hours", session: true, pct, resetsAt: null }],
    });
    const asked: (readonly string[])[] = [];
    let answer: ProviderUsage = reading(10);
    const collectFn = (skip: readonly string[]) => {
        asked.push(skip);

        return Promise.resolve(skip.includes("anthropic") ? [] : [answer]);
    };

    assert.equal((await keep([], collectFn))[0]?.buckets[0]?.pct, 10);

    answer = { id: "anthropic", name: "Anthropic", buckets: [], error: "HTTP 429" };
    time = 1000;

    const limited = (await keep([], collectFn))[0];

    assert.equal(limited?.buckets[0]?.pct, 10);
    assert.match(limited?.error ?? "", /Rate limited.*last reading/);

    time = 60_000;

    const backedOff = (await keep([], collectFn))[0];

    assert.deepEqual(asked.at(-1), ["anthropic"]);
    assert.equal(backedOff?.buckets[0]?.pct, 10);

    time = 400_000;
    answer = reading(12);

    const recovered = (await keep([], collectFn))[0];

    assert.equal(recovered?.error, undefined);
    assert.equal(recovered?.buckets[0]?.pct, 12);
});
