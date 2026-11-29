import { actionRef } from "../../shared/extension-api.ts";
import { isRecord } from "../../shared/guards.ts";

/** One rate-limit window: a share of its limit and, when the provider says, when it resets. */
export type Bucket = {
    label: string;
    /** The five-hour session window: the one the status bar shows. */
    session: boolean;
    pct: number;
    /** Epoch ms. */
    resetsAt: number | null;
};

/** One Anthropic limit-reset grant: a pack of resets that refill the limits it names. */
export type ResetGrant = {
    id: string;
    label: string;
    left: number;
    total: number;
    /** Epoch ms: the grant expires then. */
    endsAt: number | null;
    /** Usable now; when not, `reason` may say why. */
    usable: boolean;
    reason: string | null;
};

export type ProviderUsage = {
    /** `anthropic`, `opencode-go`, `codex` or `kiro`. */
    id: string;
    name: string;
    buckets: Bucket[];
    /** Only providers that grant resets (Anthropic) have the list, empty when there are none. */
    resets?: ResetGrant[];
    /** Set instead of buckets when the provider could not be read. */
    error?: string;
};

/** The providers this extension can read, in the order the popover lists them. */
export const PROVIDERS = [
    { id: "anthropic", name: "Anthropic" },
    { id: "opencode-go", name: "OpenCode Go" },
    { id: "codex", name: "OpenAI Codex" },
    { id: "kiro", name: "Kiro" },
] as const;

/** The owner's choice: provider ids that are not shown (and not asked). Everything else is on. */
export type Settings = { hidden: string[] };

export type UsageResult = { providers: ProviderUsage[]; at: number };

function bucket(value: unknown): Bucket {
    if (
        isRecord(value) &&
        typeof value["label"] === "string" &&
        typeof value["session"] === "boolean" &&
        typeof value["pct"] === "number" &&
        (typeof value["resetsAt"] === "number" || value["resetsAt"] === null)
    ) {
        return {
            label: value["label"],
            session: value["session"],
            pct: value["pct"],
            resetsAt: value["resetsAt"],
        };
    }
    throw new Error("Invalid usage window");
}

function grant(value: unknown): ResetGrant {
    if (
        isRecord(value) &&
        typeof value["id"] === "string" &&
        typeof value["label"] === "string" &&
        typeof value["left"] === "number" &&
        typeof value["total"] === "number" &&
        (typeof value["endsAt"] === "number" || value["endsAt"] === null) &&
        typeof value["usable"] === "boolean" &&
        (typeof value["reason"] === "string" || value["reason"] === null)
    ) {
        return {
            id: value["id"],
            label: value["label"],
            left: value["left"],
            total: value["total"],
            endsAt: value["endsAt"],
            usable: value["usable"],
            reason: value["reason"],
        };
    }
    throw new Error("Invalid reset grant");
}

function parseProvider(value: unknown): ProviderUsage {
    if (
        isRecord(value) &&
        typeof value["id"] === "string" &&
        typeof value["name"] === "string" &&
        Array.isArray(value["buckets"])
    ) {
        return {
            id: value["id"],
            name: value["name"],
            buckets: value["buckets"].map(bucket),
            ...(Array.isArray(value["resets"]) ? { resets: value["resets"].map(grant) } : {}),
            ...(typeof value["error"] === "string" ? { error: value["error"] } : {}),
        };
    }
    throw new Error("Invalid provider usage");
}

function parse(value: unknown): UsageResult {
    if (isRecord(value) && Array.isArray(value["providers"]) && typeof value["at"] === "number") {
        return { providers: value["providers"].map(parseProvider), at: value["at"] };
    }
    throw new Error("Invalid usage result");
}

function parseSettings(value: unknown): Settings {
    if (
        isRecord(value) &&
        Array.isArray(value["hidden"]) &&
        value["hidden"].every((id) => typeof id === "string")
    ) {
        return { hidden: value["hidden"] };
    }
    throw new Error("Invalid usage settings");
}

export const settings = actionRef<undefined, Settings>("usage-limits", "settings", parseSettings);
export const setShown = actionRef<{ id: string; shown: boolean }, Settings>(
    "usage-limits",
    "setShown",
    parseSettings,
);

/** The details toggles tell the status item to read again at once. */
export const SETTINGS_CHANGED = "usage-limits:settings-changed";

/** Spends one reset of the grant. Irreversible: the browser asks before it calls. */
export const spendReset = actionRef<{ id: string }, null>("usage-limits", "spendReset", () => null);

/** Claude Code's own check on a grant id before it claims one. */
export const GRANT_ID = /^[a-z0-9_-]{1,40}$/;

export const providers = actionRef<{ fresh?: boolean } | undefined, UsageResult>(
    "usage-limits",
    "providers",
    parse,
);

const READERS: Record<string, string | undefined> = {
    anthropic: "anthropic",
    "opencode-go": "opencode-go",
    openai: "codex",
    "openai-codex": "codex",
    "kiro-acp": "kiro",
};

/** Pi's provider id → the id of the reader that serves it. */
export function readerFor(model: string | null): string | null {
    return READERS[model?.split("/")[0] ?? ""] ?? null;
}
