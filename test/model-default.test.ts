import assert from "node:assert/strict";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { it } from "node:test";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import { fauxProvider, type Provider, type RefreshModelsContext } from "@earendil-works/pi-ai";
import { ModelRuntime } from "@earendil-works/pi-coding-agent";
import { createRegistry, Harness } from "@earendil-works/pi-durable";
import { NodeExecutionEnv } from "@earendil-works/pi-durable/env/node";
import { openNodeSqliteStorage } from "@earendil-works/pi-durable/storage/sqlite/node";

import { CatalogRefresh, fallbackModel, piDefault } from "../server/model-default.ts";
import { Sessions } from "../server/sessions.ts";

const gone = { provider: "kiro-acp", modelId: "claude-opus-5" };
const alive = { provider: "kiro-acp", modelId: "auto" };
const fallback = { provider: "openai", modelId: "gpt-6.1-sol" };

async function withSessions(
    available: (() => Promise<readonly { provider: string; id: string }[]>) | undefined,
    run: (sessions: Sessions, harness: Harness) => Promise<void>,
): Promise<void> {
    const dir = await mkdtemp(join(tmpdir(), "model-default-"));
    const models = await ModelRuntime.create();
    const harness = await Harness.open(
        await openNodeSqliteStorage(join(dir, "state.sqlite")),
        { models, registry: createRegistry(), env: () => new NodeExecutionEnv({ cwd: dir }) },
        BACKGROUND_CONTEXT,
    );

    try {
        await run(
            new Sessions({
                harness,
                model: fallback,
                level: "high",
                models,
                ...(available === undefined ? {} : { available }),
                context: BACKGROUND_CONTEXT,
            }),
            harness,
        );
    } finally {
        await harness.close(BACKGROUND_CONTEXT);
        await rm(dir, { recursive: true, force: true });
    }
}

const list = () => Promise.resolve([{ provider: "kiro-acp", id: "auto" }]);

void it("a saved default that is no longer available gives way to the fallback, and stays saved", async () => {
    await withSessions(list, async (sessions) => {
        await sessions.setDefaults(gone, "low");

        assert.deepEqual(await sessions.starting(), { model: fallback, thinkingLevel: "high" });
        assert.deepEqual(
            (await (await sessions.create("/tmp")).agent(BACKGROUND_CONTEXT)).model,
            fallback,
        );
        assert.deepEqual((await sessions.defaults())?.model, gone);
    });
});

void it("a saved default that is available is used", async () => {
    await withSessions(list, async (sessions) => {
        await sessions.setDefaults(alive, "low");

        assert.deepEqual(await sessions.starting(), { model: alive, thinkingLevel: "low" });
        assert.deepEqual(
            (await (await sessions.create("/tmp")).agent(BACKGROUND_CONTEXT)).model,
            alive,
        );
    });
});

void it("a list that is empty or unreadable does not condemn the saved default", async () => {
    for (const available of [
        () => Promise.resolve([]),
        () => Promise.reject(new Error("still loading")),
    ]) {
        await withSessions(available, async (sessions) => {
            await sessions.setDefaults(gone, "low");

            assert.deepEqual((await sessions.starting()).model, gone);
        });
    }
});

void it("with nothing saved, a new session starts on the fallback", async () => {
    await withSessions(list, async (sessions) => {
        assert.deepEqual(await sessions.starting(), { model: fallback, thinkingLevel: "high" });
    });
});

void it("the fallback is MODEL, then Pi's default with its level, then the built-in model", () => {
    const pi = { model: { provider: "kiro-acp", modelId: "auto" }, thinkingLevel: "medium" };

    assert.deepEqual(fallbackModel("a/b/c", pi), {
        model: { provider: "a", modelId: "b/c" },
        thinkingLevel: "off",
    });
    assert.deepEqual(fallbackModel(undefined, pi), { model: pi.model, thinkingLevel: "medium" });
    assert.deepEqual(fallbackModel(undefined, { model: pi.model, thinkingLevel: "nonsense" }), {
        model: pi.model,
        thinkingLevel: "off",
    });
    assert.deepEqual(fallbackModel(undefined, {}), { model: fallback, thinkingLevel: "off" });
    assert.throws(() => fallbackModel("nonsense", pi), /MODEL must be/);
});

void it("Pi's default is read from the agent dir's settings.json", async () => {
    const agentDir = await mkdtemp(join(tmpdir(), "pi-default-"));
    const previous = process.env["PI_CODING_AGENT_DIR"];

    try {
        await writeFile(
            join(agentDir, "settings.json"),
            JSON.stringify({
                defaultProvider: "kiro-acp",
                defaultModel: "auto",
                defaultThinkingLevel: "high",
            }),
        );
        process.env["PI_CODING_AGENT_DIR"] = agentDir;

        assert.deepEqual(piDefault(), {
            model: { provider: "kiro-acp", modelId: "auto" },
            thinkingLevel: "high",
        });
        assert.deepEqual(fallbackModel(undefined), {
            model: { provider: "kiro-acp", modelId: "auto" },
            thinkingLevel: "high",
        });
        assert.deepEqual(fallbackModel("x/y").model, { provider: "x", modelId: "y" });
    } finally {
        if (previous === undefined) {
            delete process.env["PI_CODING_AGENT_DIR"];
        } else {
            process.env["PI_CODING_AGENT_DIR"] = previous;
        }

        await rm(agentDir, { recursive: true, force: true });
    }
});

/** A dynamic provider: the models it lists change when a refresh publishes them. */
function dynamicProvider(
    id: string,
    network: (
        context: RefreshModelsContext,
        publish: (ids: string[]) => Promise<boolean>,
    ) => Promise<void>,
): Provider {
    const faux = fauxProvider({ provider: id, models: [{ id: "old" }] });
    const [template] = faux.provider.getModels();
    let models = faux.provider.getModels();

    if (template === undefined) {
        throw new Error("the faux provider has no model");
    }

    return {
        ...faux.provider,
        getModels: () => models,
        refreshModels: async (context) => {
            if (!context.allowNetwork) {
                return;
            }

            await network(context, (ids) =>
                context.publish({
                    update: () => {
                        models = ids.map((name) => ({ ...template, id: name }));
                    },
                }),
            );
        },
    };
}

async function withRuntime(
    run: (runtime: ModelRuntime, dir: string) => Promise<void>,
): Promise<void> {
    const dir = await mkdtemp(join(tmpdir(), "model-refresh-"));
    const offline = process.env["PI_OFFLINE"];

    delete process.env["PI_OFFLINE"];

    try {
        await run(
            await ModelRuntime.create({
                refreshOnCreate: false,
                modelsPath: null,
                modelsStorePath: join(dir, "models-store.json"),
                authPath: join(dir, "auth.json"),
            }),
            dir,
        );
    } finally {
        if (offline !== undefined) {
            process.env["PI_OFFLINE"] = offline;
        }

        await rm(dir, { recursive: true, force: true });
    }
}

const idsOf = (runtime: ModelRuntime, provider: string) =>
    runtime.getModels(provider).map((model) => model.id);

const quick = (runtime: ModelRuntime, logged: string[]) =>
    new CatalogRefresh(runtime, {
        signal: new AbortController().signal,
        log: (message) => logged.push(message),
        debounceMs: 20,
    });

void it("a registered provider's models are replaced by what its refresh publishes", async () => {
    await withRuntime(async (runtime) => {
        const logged: string[] = [];
        const refresh = quick(runtime, logged);

        refresh.register(
            dynamicProvider("dyn", async (_context, publish) => {
                await publish(["new-1", "new-2"]);
            }),
        );
        await refresh.idle();

        assert.deepEqual(idsOf(runtime, "dyn"), ["new-1", "new-2"]);
        assert.deepEqual(logged, []);
    });
});

void it("a provider whose refresh throws is logged once and not asked again until a change", async () => {
    await withRuntime(async (runtime) => {
        const logged: string[] = [];
        let calls = 0;
        const refresh = quick(runtime, logged);

        refresh.register(
            dynamicProvider("bad", () => {
                calls += 1;

                return Promise.reject(new Error("kiro-cli is not installed"));
            }),
        );
        await refresh.idle();
        await new Promise((done) => setTimeout(done, 100));

        assert.equal(calls, 1);
        assert.equal(logged.length, 1);
        assert.match(logged[0] ?? "", /bad.*kiro-cli is not installed/);
        assert.deepEqual(idsOf(runtime, "bad"), ["old"]);
    });
});

function gate() {
    let open = (): void => undefined;
    const promise = new Promise<void>((resolve) => {
        open = resolve;
    });

    return { promise, open };
}

void it("a refresh superseded by another registration mid-flight is asked again and lands", async () => {
    await withRuntime(async (runtime) => {
        const logged: string[] = [];
        const refresh = quick(runtime, logged);
        const started = gate();
        const release = gate();
        let calls = 0;

        refresh.register(
            dynamicProvider("slow", async (_context, publish) => {
                calls += 1;

                if (calls === 1) {
                    started.open();
                    await release.promise;
                }

                await publish(["fresh"]);
            }),
        );
        await started.promise;
        // Pi rebuilds its providers on this registration: the refresh in flight is dropped without a word.
        refresh.register(dynamicProvider("other", () => Promise.resolve()));
        release.open();
        await refresh.idle();

        assert.equal(calls, 2);
        assert.deepEqual(idsOf(runtime, "slow"), ["fresh"]);
        assert.deepEqual(logged, []);
    });
});

void it("unregistering takes the provider away, and its refresh is gone with it", async () => {
    await withRuntime(async (runtime) => {
        const logged: string[] = [];
        const refresh = quick(runtime, logged);
        const unregister = refresh.register(dynamicProvider("gone", () => Promise.resolve()));

        unregister();
        await refresh.idle();

        assert.deepEqual(idsOf(runtime, "gone"), []);
        assert.deepEqual(logged, []);
    });
});

void it("an unregister of a provider a reload already replaced leaves the new one", async () => {
    await withRuntime(async (runtime) => {
        const refresh = quick(runtime, []);
        const first = refresh.register(dynamicProvider("kiro", () => Promise.resolve()));

        refresh.register(
            dynamicProvider("kiro", async (_context, publish) => {
                await publish(["v2"]);
            }),
        );
        first();
        await refresh.idle();

        assert.deepEqual(idsOf(runtime, "kiro"), ["v2"]);
    });
});

void it("stopping lets nothing run and logs nothing", async () => {
    await withRuntime(async (runtime) => {
        const logged: string[] = [];
        const stop = new AbortController();
        const refresh = new CatalogRefresh(runtime, {
            signal: stop.signal,
            log: (message) => logged.push(message),
            debounceMs: 20,
        });

        refresh.register(dynamicProvider("late", () => Promise.reject(new Error("never asked"))));
        stop.abort();
        refresh.stop();
        await refresh.idle();

        assert.deepEqual(logged, []);
    });
});
