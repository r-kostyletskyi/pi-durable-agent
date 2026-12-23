/**
 * Readers for the providers' usage endpoints, ported from Pi Pocket's `usage-limits`. They are
 * undocumented endpoints: a change on the provider's side shows as an error row, never a crash.
 * Tokens come in as arguments and are never logged or returned.
 */
import { execFile, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { stripVTControlCharacters } from "node:util";

import type { ResolveModelAuth } from "../../../server/sdk.ts";
import { recordOf } from "../../../shared/guards.ts";
import { PROVIDERS, type Bucket, type ProviderUsage, type ResetGrant } from "../refs.ts";

/** Anthropic reports limit resets only to the Claude Code CLI surface. */
const CLAUDE_CLI_UA = "claude-cli/2.19.1 (external, cli)";
const TIMEOUT_MS = 15_000;

export type Fetch = typeof globalThis.fetch;

/** GET, or POST with `post` as the JSON body. */
async function getJson(
    fetch: Fetch,
    url: string,
    headers: Record<string, string>,
    signal: AbortSignal,
    post?: unknown,
): Promise<Record<string, unknown>> {
    const response = await fetch(url, {
        ...(post === undefined
            ? { headers }
            : {
                  method: "POST",
                  headers: { ...headers, "content-type": "application/json" },
                  body: JSON.stringify(post),
              }),
        redirect: "error",
        signal: AbortSignal.any([signal, AbortSignal.timeout(TIMEOUT_MS)]),
    });

    if (!response.ok) {
        await response.body?.cancel();
        throw new Error(`HTTP ${String(response.status)}`);
    }

    const body = recordOf(await response.json());

    if (body === undefined) {
        throw new Error("Unexpected response");
    }

    return body;
}

/** ISO strings from the usage endpoints, epoch seconds or milliseconds elsewhere. */
export function toMs(value: unknown): number | null {
    if (typeof value === "number" || (typeof value === "string" && /^\d+$/.test(value))) {
        const numeric = Number(value);

        return numeric > 0 ? (numeric < 1e12 ? numeric * 1000 : numeric) : null;
    }

    if (typeof value === "string") {
        const parsed = Date.parse(value);

        return Number.isNaN(parsed) ? null : parsed;
    }

    return null;
}

function add(
    buckets: Bucket[],
    label: string,
    session: boolean,
    pct: unknown,
    resetsAt: unknown,
): void {
    if (typeof pct === "number" && Number.isFinite(pct)) {
        buckets.push({ label, session, pct, resetsAt: toMs(resetsAt) });
    }
}

/** The token a request would carry: the API key, else the Bearer of the headers. */
function tokenOf(auth: Awaited<ReturnType<ResolveModelAuth>>): string | undefined {
    for (const [key, value] of Object.entries(auth?.headers ?? {})) {
        if (key.toLowerCase() === "authorization" && value !== null) {
            return value.replace(/^Bearer\s+/i, "");
        }
    }

    return auth?.apiKey;
}

const ANTHROPIC_WINDOWS: [string, string][] = [
    ["five_hour", "5 hours"],
    ["seven_day", "7 days"],
    ["seven_day_opus", "7 days Opus"],
    ["seven_day_sonnet", "7 days Sonnet"],
];

export async function readAnthropic(
    resolveAuth: ResolveModelAuth,
    fetch: Fetch,
    signal: AbortSignal,
): Promise<ProviderUsage | undefined> {
    const token = await subscriptionToken(resolveAuth, signal);

    if (token === undefined) {
        return undefined;
    }

    const headers = anthropicHeaders(token);
    const [body, plan] = await Promise.all([
        // `cedar_ember=1` adds the limit-reset grants, as Claude Code's `/limit-reset` asks.
        getJson(
            fetch,
            "https://api.anthropic.com/api/oauth/usage?cedar_ember=1&skip_spend=1",
            headers,
            signal,
        ),
        // The plan only decorates the name: a failing profile read must not fail the usage row.
        getJson(fetch, "https://api.anthropic.com/api/oauth/profile", headers, signal).then(
            anthropicPlan,
            () => undefined,
        ),
    ]);
    const buckets: Bucket[] = [];

    for (const [id, label] of ANTHROPIC_WINDOWS) {
        const window = recordOf(body[id]);

        add(buckets, label, id === "five_hour", window?.["utilization"], window?.["resets_at"]);
    }

    return {
        id: "anthropic",
        name: plan === undefined ? "Anthropic" : `Anthropic (${plan})`,
        buckets,
        resets: resetGrants(body["cedar_ember"]),
    };
}

function anthropicHeaders(token: string): Record<string, string> {
    return {
        authorization: `Bearer ${token}`,
        "anthropic-beta": "oauth-2025-04-20",
        "user-agent": CLAUDE_CLI_UA,
    };
}

async function subscriptionToken(
    resolveAuth: ResolveModelAuth,
    signal: AbortSignal,
): Promise<string | undefined> {
    const token = tokenOf(await resolveAuth("anthropic", signal));

    // Usage limits belong to a subscription: an API key has none.
    return token?.startsWith("sk-ant-oat") === true ? token : undefined;
}

/** The `cedar_ember` block's grants; a malformed one is dropped, a missing block is no grants. */
export function resetGrants(value: unknown): ResetGrant[] {
    const grants = recordOf(value)?.["grants"];

    return (Array.isArray(grants) ? grants : []).flatMap((each): ResetGrant[] => {
        const grant = recordOf(each);
        const id = grant?.["id"];
        const label = grant?.["label"];
        const left = grant?.["resets_left"];
        const total = grant?.["resets_total"];
        const reason = grant?.["unavailable_reason"];

        if (
            typeof id !== "string" ||
            typeof label !== "string" ||
            typeof left !== "number" ||
            typeof total !== "number"
        ) {
            return [];
        }

        return [
            {
                id,
                label,
                left,
                total,
                endsAt: toMs(grant?.["ends_at"]),
                usable: grant?.["usable_now"] === true && grant["paused"] !== true,
                reason: typeof reason === "string" ? reason : null,
            },
        ];
    });
}

/**
 * Spends one reset of a grant, as Claude Code's `/limit-reset` does. Irreversible: the request id
 * lets the server drop a repeat of this same request, never a second click.
 */
export async function spendAnthropicReset(
    resolveAuth: ResolveModelAuth,
    fetch: Fetch,
    signal: AbortSignal,
    grantId: string,
): Promise<void> {
    const token = await subscriptionToken(resolveAuth, signal);

    if (token === undefined) {
        throw new Error("Anthropic is not signed in with a subscription");
    }

    const headers = anthropicHeaders(token);
    const profile = await getJson(
        fetch,
        "https://api.anthropic.com/api/oauth/profile",
        headers,
        signal,
    );
    const org = recordOf(profile["organization"])?.["uuid"];

    if (typeof org !== "string" || !/^[0-9a-f-]{36}$/i.test(org)) {
        throw new Error("The Anthropic profile has no organization");
    }

    const answer = await getJson(
        fetch,
        `https://api.anthropic.com/api/organizations/${org}/reset_rate_limits`,
        headers,
        signal,
        { program: "cedar_ember", grant_id: grantId, request_id: randomUUID() },
    );
    const result = answer["result"];
    const reason = answer["reason"];

    if (result !== "reset") {
        throw new Error(
            `Not reset: ${typeof result === "string" ? result : "no answer"}${typeof reason === "string" ? ` (${reason})` : ""}`,
        );
    }
}

/** `claude_max` + `default_claude_max_5x` → `Max 5x`; `claude_pro` → `Pro`. */
export function anthropicPlan(profile: Record<string, unknown>): string | undefined {
    const org = recordOf(profile["organization"]);
    const type = org?.["organization_type"];
    const tier = org?.["rate_limit_tier"];
    const kind = typeof type === "string" ? /^claude_([a-z]+)$/.exec(type)?.[1] : undefined;

    if (kind === undefined) {
        return undefined;
    }

    const multiplier = typeof tier === "string" ? /_(\d+x)$/.exec(tier)?.[1] : undefined;

    return `${kind[0]?.toUpperCase() ?? ""}${kind.slice(1)}${multiplier === undefined ? "" : ` ${multiplier}`}`;
}

const OPENCODE_WINDOWS: Record<string, [string, boolean]> = {
    rolling: ["5 hours", true],
    weekly: ["7 days", false],
    monthly: ["Month", false],
};

export async function readOpencodeGo(
    resolveAuth: ResolveModelAuth,
    fetch: Fetch,
    signal: AbortSignal,
): Promise<ProviderUsage | undefined> {
    const token = tokenOf(await resolveAuth("opencode-go", signal));

    if (token === undefined) {
        return undefined;
    }

    const body = await getJson(
        fetch,
        "https://opencode.ai/zen/go/v1/usage",
        { authorization: `Bearer ${token}` },
        signal,
    );
    const buckets: Bucket[] = [];

    for (const [id, value] of Object.entries(recordOf(body["usage"]) ?? {})) {
        const [label, session] = OPENCODE_WINDOWS[id] ?? [id, false];
        const window = recordOf(value);

        add(buckets, label, session, window?.["percent"], window?.["resetsAt"]);
    }

    return { id: "opencode-go", name: "OpenCode Go", buckets };
}

function codexWindow(buckets: Bucket[], label: string, session: boolean, value: unknown): void {
    const window = recordOf(value);

    add(buckets, label, session, window?.["used_percent"], window?.["reset_at"]);
}

/**
 * Pi's OpenAI token is refused by the ChatGPT backend (it answers 401 to it), so this reads the
 * Codex CLI's own sign-in: `$CODEX_HOME/auth.json`, `~/.codex/auth.json` by default.
 */
export async function readCodex(
    fetch: Fetch,
    signal: AbortSignal,
    home: string = process.env["CODEX_HOME"] ?? join(homedir(), ".codex"),
): Promise<ProviderUsage | undefined> {
    let tokens: Record<string, unknown> | undefined;

    try {
        tokens = recordOf(
            recordOf(JSON.parse(await readFile(join(home, "auth.json"), "utf8")))?.["tokens"],
        );
    } catch {
        return undefined;
    }

    const access = tokens?.["access_token"];
    const account = tokens?.["account_id"];

    if (
        typeof access !== "string" ||
        typeof account !== "string" ||
        access === "" ||
        account === ""
    ) {
        return undefined;
    }

    const body = await getJson(
        fetch,
        "https://chatgpt.com/backend-api/wham/usage",
        { authorization: `Bearer ${access}`, "chatgpt-account-id": account },
        signal,
    );
    const limit = recordOf(body["rate_limit"]);
    const buckets: Bucket[] = [];

    codexWindow(buckets, "5 hours", true, limit?.["primary_window"]);
    codexWindow(buckets, "7 days", false, limit?.["secondary_window"]);

    const plan = body["plan_type"];

    return {
        id: "codex",
        name: typeof plan === "string" && plan !== "" ? `OpenAI Codex (${plan})` : "OpenAI Codex",
        buckets,
    };
}

const KIRO_REQUESTS = [
    {
        jsonrpc: "2.0",
        id: 1,
        method: "initialize",
        params: { protocolVersion: 1, clientCapabilities: {} },
    },
    // What kiro-cli's own `/usage` panel asks; it needs no session.
    { jsonrpc: "2.0", id: 2, method: "_kiro/account/getUsage", params: {} },
];

/** stdout and stderr of one kiro-cli run; undefined without kiro-cli. */
function kiroCli(args: string[], signal: AbortSignal): Promise<string | undefined> {
    return new Promise((resolve, reject) => {
        // The caller's signal is the timed one: a timer here would only ever be cut short by it.
        execFile("kiro-cli", args, { signal }, (error, stdout, stderr) => {
            if (error === null) {
                resolve(stdout + stderr);
            } else if ("code" in error && error.code === "ENOENT") {
                resolve(undefined);
            } else {
                reject(new Error(`kiro-cli ${args.join(" ")} failed`));
            }
        });
    });
}

/** The `result` of `_kiro/account/getUsage` from kiro-cli's v3 ACP server. */
function kiroAcpUsage(signal: AbortSignal): Promise<unknown> {
    return new Promise((resolve, reject) => {
        // The caller's signal is the timed one; aborting it kills the process.
        const child = spawn("kiro-cli", ["acp", "--agent-engine=v3", "--auth-method=cli"], {
            signal,
            stdio: ["pipe", "pipe", "ignore"],
        });

        child.on("error", () => reject(new Error("kiro-cli acp failed")));
        // Settles nothing once the answer is in: the kill below is what ends it then.
        child.on("exit", () => reject(new Error("kiro-cli acp exited")));
        createInterface({ input: child.stdout }).on("line", (line) => {
            let message: Record<string, unknown> | undefined;

            try {
                message = recordOf(JSON.parse(line));
            } catch {
                return;
            }

            if (message?.["id"] !== 2) {
                return;
            }

            child.kill();

            if ("result" in message) {
                resolve(message["result"]);
            } else {
                reject(new Error("kiro-cli usage failed"));
            }
        });
        child.stdin.write(KIRO_REQUESTS.map((each) => `${JSON.stringify(each)}\n`).join(""));
    });
}

/**
 * kiro-cli 3.0 made v3 the default engine, and v3 hands `/usage` to the model, so from 3.0 the
 * answer comes from the ACP method its `/usage` panel calls. Before 3.0 there was no such method
 * (2.19.1 answered -32601) and `/usage` printed a text report. Undefined without kiro-cli.
 */
async function runKiroUsage(signal: AbortSignal): Promise<unknown> {
    const version = await kiroCli(["--version"], signal);

    if (version === undefined) {
        return undefined;
    }

    const major = /(\d+)\.\d+\.\d+/.exec(version)?.[1];

    if (major === undefined) {
        throw new Error("Unexpected kiro-cli version");
    }

    return Number(major) >= 3
        ? kiroAcpUsage(signal)
        : kiroCli(["chat", "--no-interactive", "/usage"], signal);
}

/** The text report of kiro-cli before 3.0. */
function parseKiroReport(raw: string): ProviderUsage {
    const text = stripVTControlCharacters(raw);
    const header = /Estimated Usage \| resets on ([^|]+) \| (.+)/.exec(text);
    const pct = /([0-9]+(?:\.[0-9]+)?)\s*%/.exec(text)?.[1];

    if (header === null || pct === undefined) {
        throw new Error("Unexpected kiro-cli output");
    }

    const buckets: Bucket[] = [];

    add(buckets, "Credits", true, Number(pct), header[1]?.trim());

    return { id: "kiro", name: `Kiro (${header[2]?.trim() ?? ""})`, buckets };
}

/**
 * Plan credits are not on the ACP wire of a chat, so this asks kiro-cli the way its `/usage` does
 * for the installed version. Both sources are undocumented: a change shows as an error row. Without
 * kiro-cli the provider is absent.
 */
export async function readKiro(
    signal: AbortSignal,
    run: (signal: AbortSignal) => Promise<unknown> = runKiroUsage,
): Promise<ProviderUsage | undefined> {
    const raw = await run(signal);

    if (raw === undefined) {
        return undefined;
    }

    if (typeof raw === "string") {
        return parseKiroReport(raw);
    }

    const result = recordOf(raw);
    const data = recordOf(result?.["data"]);
    const plan = data?.["planName"];
    const breakdowns = data?.["usageBreakdowns"];

    if (typeof plan !== "string" || !Array.isArray(breakdowns)) {
        const message = result?.["message"];

        throw new Error(
            typeof message === "string" && message !== "" ? message : "Unexpected kiro-cli usage",
        );
    }

    const buckets: Bucket[] = [];

    for (const each of breakdowns) {
        const breakdown = recordOf(each);
        const used = breakdown?.["used"];
        const limit = breakdown?.["limit"];
        const label = breakdown?.["displayName"];

        if (typeof used === "number" && typeof limit === "number" && limit > 0) {
            add(
                buckets,
                typeof label === "string" ? label : "Credits",
                true,
                (used / limit) * 100,
                data?.["billingCycleReset"],
            );
        }
    }

    return { id: "kiro", name: `Kiro (${plan})`, buckets };
}

/** Every provider this machine is signed in to; one that fails is a row with an error. */
export async function collect(
    resolveAuth: ResolveModelAuth,
    fetch: Fetch,
    signal: AbortSignal,
    options: {
        codexHome?: string;
        hidden?: readonly string[];
        kiro?: (signal: AbortSignal) => Promise<string | undefined>;
    } = {},
): Promise<ProviderUsage[]> {
    const readers: Record<string, () => Promise<ProviderUsage | undefined>> = {
        anthropic: () => readAnthropic(resolveAuth, fetch, signal),
        "opencode-go": () => readOpencodeGo(resolveAuth, fetch, signal),
        codex: () => readCodex(fetch, signal, options.codexHome),
        kiro: () => readKiro(signal, options.kiro),
    };
    // A hidden provider is not asked at all.
    const jobs = PROVIDERS.filter((each) => !(options.hidden ?? []).includes(each.id)).map(
        (each) => [each.id, each.name, readers[each.id]?.() ?? Promise.resolve(undefined)] as const,
    );
    const settled = await Promise.allSettled(jobs.map(([, , job]) => job));
    const out: ProviderUsage[] = [];

    settled.forEach((result, index) => {
        const [id, name] = jobs[index] ?? ["", ""];

        if (result.status === "fulfilled") {
            if (result.value !== undefined) {
                out.push(result.value);
            }
        } else {
            out.push({
                id,
                name,
                buckets: [],
                error: result.reason instanceof Error ? result.reason.message : "Unavailable",
            });
        }
    });

    return out;
}
