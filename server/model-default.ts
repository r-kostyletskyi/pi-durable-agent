/**
 * The model a new session starts with when none was chosen, or when the one that was has gone, and the refresh
 * of the model catalogs. Pi's own `defaultProvider`, `defaultModel` and `defaultThinkingLevel` are read here and
 * nowhere else.
 */

import type { Provider } from "@earendil-works/pi-ai";
import {
    MODEL_THINKING_LEVELS,
    type ModelThinkingLevel,
} from "@earendil-works/pi-ai/providers/model-schema";
import { SettingsManager } from "@earendil-works/pi-coding-agent";

export type ModelRef = { provider: string; modelId: string };
export type StartingModel = { model: ModelRef; thinkingLevel: ModelThinkingLevel };

/** What nothing else names. */
export const BUILT_IN_MODEL = "openai/gpt-6.1-sol";

/** `provider/modelId`, the form of `MODEL`; the id may hold slashes after the first. */
export function parseModel(spec: string): ModelRef | undefined {
    const slash = spec.indexOf("/");
    const provider = spec.slice(0, slash);
    const modelId = spec.slice(slash + 1);

    return slash === -1 || provider === "" || modelId === "" ? undefined : { provider, modelId };
}

/** Pi's `settings.json` default, read through the manager Pi itself uses. */
export function piDefault(): { model?: ModelRef; thinkingLevel?: string } {
    const settings = SettingsManager.create(process.cwd());
    const provider = settings.getDefaultProvider();
    const modelId = settings.getDefaultModel();
    const thinkingLevel = settings.getDefaultThinkingLevel();

    return {
        ...(provider !== undefined && modelId !== undefined
            ? { model: { provider, modelId } }
            : {}),
        ...(thinkingLevel === undefined ? {} : { thinkingLevel }),
    };
}

/**
 * The model a session starts with when no usable default is saved: `MODEL`, else Pi's own default (with its
 * thinking level; a level the model lacks is clamped where the session is made), else the built-in one.
 * Throws when `MODEL` is not `provider/modelId`.
 */
export function fallbackModel(
    env: string | undefined,
    pi: { model?: ModelRef; thinkingLevel?: string } = piDefault(),
): StartingModel {
    if (env !== undefined && env !== "") {
        const model = parseModel(env);

        if (model === undefined) {
            throw new Error(`MODEL must be "provider/modelId", not "${env}"`);
        }

        return { model, thinkingLevel: "off" };
    }

    if (pi.model !== undefined) {
        return {
            model: pi.model,
            thinkingLevel:
                MODEL_THINKING_LEVELS.find((level) => level === pi.thinkingLevel) ?? "off",
        };
    }

    const model = parseModel(BUILT_IN_MODEL);

    if (model === undefined) {
        throw new Error("BUILT_IN_MODEL is not provider/modelId");
    }

    return { model, thinkingLevel: "off" };
}

/** What the catalog refresh needs of `ModelRuntime`. */
export type CatalogRuntime = {
    registerNativeProvider: (provider: Provider) => void;
    getRegisteredNativeProvider: (id: string) => Provider | undefined;
    unregisterProvider: (id: string) => void;
    refresh: (options: { providers?: readonly string[]; signal: AbortSignal }) => Promise<{
        aborted: boolean;
        errors: ReadonlyMap<string, Error>;
    }>;
};

/** Pi's own limit for a network refresh of the catalogs. */
const REFRESH_TIMEOUT_MS = 15_000;
/** The quiet time after the last registration change before the refresh runs. */
const REFRESH_DEBOUNCE_MS = 300;

/**
 * Asks providers for their real model lists, in the background and off every request. The runtime decides
 * whether the network is allowed (`PI_OFFLINE` turns it off).
 *
 * Registering or unregistering a provider makes the runtime rebuild its providers, and a rebuild aborts every
 * refresh in flight and drops what it would have published, without a word in the result. So a refresh is not
 * trusted until no change happened while it ran: the providers asked stay `pending`, a change schedules the next
 * run ~300 ms after the last one, and a provider leaves `pending` only when a run that no change interrupted
 * ended without an error for it. A provider that keeps failing is logged and left pending: it is asked again
 * with the next change, never in a loop.
 */
export class CatalogRefresh {
    readonly #runtime: CatalogRuntime;
    readonly #signal: AbortSignal;
    readonly #log: (message: string) => void;
    readonly #debounceMs: number;
    readonly #timeoutMs: number;
    readonly #pending = new Set<string>();
    /** Every provider, not only the pending ones, is asked in the next run. */
    #all = false;
    /** Counts registrations and unregistrations: a run that saw it move was interrupted. */
    #epoch = 0;
    #timer: NodeJS.Timeout | undefined;
    #running: Promise<void> | undefined;
    #again = false;

    constructor(
        runtime: CatalogRuntime,
        options: {
            signal: AbortSignal;
            log: (message: string) => void;
            debounceMs?: number;
            timeoutMs?: number;
        },
    ) {
        this.#runtime = runtime;
        this.#signal = options.signal;
        this.#log = options.log;
        this.#debounceMs = options.debounceMs ?? REFRESH_DEBOUNCE_MS;
        this.#timeoutMs = options.timeoutMs ?? REFRESH_TIMEOUT_MS;
    }

    /** Registers a provider and queues it. Returns the unregister function, which queues what is left. */
    register(native: Provider): () => void {
        this.#runtime.registerNativeProvider(native);
        this.#pending.add(native.id);
        this.#changed();

        return () => {
            // A reload registers the next version before this one's disposers run, and those
            // must not take the provider that is in force now.
            if (this.#runtime.getRegisteredNativeProvider(native.id) === native) {
                this.#runtime.unregisterProvider(native.id);
                this.#pending.delete(native.id);
            }

            this.#changed();
        };
    }

    /** Queues every provider once, for the start: what registered before it is in the same run. */
    refreshAll(): void {
        this.#all = true;
        this.#schedule();
    }

    /** Resolves when nothing is scheduled or running. */
    async idle(): Promise<void> {
        while (this.#timer !== undefined || this.#running !== undefined) {
            await (this.#running ?? new Promise((done) => setTimeout(done, 10)));
        }
    }

    stop(): void {
        clearTimeout(this.#timer);
        this.#timer = undefined;
    }

    #changed(): void {
        this.#epoch += 1;
        this.#schedule();
    }

    #schedule(): void {
        clearTimeout(this.#timer);

        if (this.#signal.aborted) {
            return;
        }

        this.#timer = setTimeout(() => {
            this.#timer = undefined;
            this.#tick();
        }, this.#debounceMs);
        this.#timer.unref();
    }

    #tick(): void {
        if (this.#running !== undefined) {
            this.#again = true;

            return;
        }

        this.#running = this.#run().finally(() => {
            this.#running = undefined;

            if (this.#again) {
                this.#again = false;
                this.#schedule();
            }
        });
    }

    async #run(): Promise<void> {
        const all = this.#all;
        const ids = [...this.#pending];

        this.#all = false;

        if (!all && ids.length === 0) {
            return;
        }

        const epoch = this.#epoch;
        const signal = AbortSignal.any([this.#signal, AbortSignal.timeout(this.#timeoutMs)]);
        let result: Awaited<ReturnType<CatalogRuntime["refresh"]>>;

        try {
            result = await this.#runtime.refresh({ ...(all ? {} : { providers: ids }), signal });
        } catch (error) {
            this.#all ||= all;

            if (!this.#signal.aborted) {
                this.#log(`pi-durable-agent: model refresh failed: ${messageOf(error)}`);
            }

            return;
        }

        if (this.#signal.aborted) {
            return;
        }

        for (const [id, error] of result.errors) {
            this.#log(`pi-durable-agent: model refresh failed for ${id}: ${messageOf(error)}`);
        }

        // Timed out, or a change interrupted it: what was asked is still pending, and a change has
        // scheduled the next run; a timeout waits for the next change.
        if (result.aborted || epoch !== this.#epoch) {
            this.#all ||= all;

            if (result.aborted) {
                this.#log(`pi-durable-agent: model refresh timed out after ${this.#timeoutMs} ms`);
            }

            return;
        }

        for (const id of ids) {
            if (!result.errors.has(id)) {
                this.#pending.delete(id);
            }
        }
    }
}

function messageOf(error: unknown): string {
    return error instanceof Error ? error.message : String(error);
}
