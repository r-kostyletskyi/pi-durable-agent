import assert from "node:assert/strict";
import { createECDH, randomBytes } from "node:crypto";
import { mkdtemp, readFile, rm, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";
import { setTimeout as delay } from "node:timers/promises";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import {
    type AssistantMessage,
    createModels,
    fauxAssistantMessage,
    fauxProvider,
} from "@earendil-works/pi-ai";
import { createRegistry, Harness } from "@earendil-works/pi-durable";
import { openNodeSqliteStorage } from "@earendil-works/pi-durable/storage/sqlite/node";

import { ActionError, type Host } from "../../server/sdk.ts";
import { testHost } from "../../test/fixtures/host.ts";
import { normalizeContact, type DeviceSubscription } from "./refs.ts";
import { pushActions, pushExtension } from "./server.ts";
import { finishedPayload, notifyAll, type Transport } from "./server/send.ts";
import { PushStore, withSubscription } from "./server/store.ts";

function device(host = "fcm.googleapis.com", id = "a"): DeviceSubscription {
    return {
        endpoint: `https://${host}/send/${id}`,
        keys: {
            p256dh: createECDH("prime256v1").generateKeys().toString("base64url"),
            auth: randomBytes(16).toString("base64url"),
        },
    };
}

void describe("push", () => {
    let dir: string;
    let store: PushStore;

    const call = (name: string, args: unknown) => {
        const action = pushActions(store)[name];

        assert.ok(action);

        return Promise.resolve(action({ args, session: null }));
    };
    const ready = async () => {
        await call("prepare", { contact: "me@example.com" });
    };

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "push-test-"));
        store = new PushStore(dir);
    });

    afterEach(async () => {
        await rm(dir, { recursive: true, force: true });
    });

    void describe("contact", () => {
        void it("accepts an email or a public https address", () => {
            assert.equal(normalizeContact(" me@example.com "), "mailto:me@example.com");
            assert.equal(normalizeContact("mailto:me@example.com"), "mailto:me@example.com");
            assert.equal(normalizeContact("https://pi.example.com"), "https://pi.example.com/");
        });

        void it("rejects blank, local and non-https contacts", () => {
            for (const bad of [
                "",
                "  ",
                "me",
                "http://pi.example.com",
                "https://localhost:8788",
                "https://192.168.1.4",
                "https://u:p@pi.example.com",
                5,
            ]) {
                assert.throws(() => normalizeContact(bad), String(bad));
            }
        });

        void it("is checked by the prepare action and makes no keys when bad", async () => {
            await assert.rejects(call("prepare", { contact: "nope" }), ActionError);
            assert.equal((await store.read()).vapid, null);
        });
    });

    void describe("subscription checks", () => {
        void it("saves a valid device only after setup", async () => {
            await assert.rejects(call("subscribe", { subscription: device() }), ActionError);
            await ready();
            await call("subscribe", { subscription: device() });

            assert.equal((await store.read()).subscriptions.length, 1);
        });

        void it("rejects endpoints that are not browser push services", async () => {
            await ready();

            for (const host of [
                "169.254.169.254",
                "localhost",
                "evil.example.com",
                "fcm.googleapis.com.evil.com",
                "updates.push.services.mozilla.com@evil.com",
            ]) {
                await assert.rejects(
                    call("subscribe", { subscription: device(host) }),
                    ActionError,
                    host,
                );
            }

            const http = device();
            const withPort = { ...device(), endpoint: "https://fcm.googleapis.com:8443/x" };
            const withAuth = { ...device(), endpoint: "https://user:pw@fcm.googleapis.com/x" };
            const withHash = { ...device(), endpoint: "https://fcm.googleapis.com/x#y" };

            for (const bad of [
                { ...http, endpoint: "http://fcm.googleapis.com/x" },
                withPort,
                withAuth,
                withHash,
            ]) {
                await assert.rejects(
                    call("subscribe", { subscription: bad }),
                    ActionError,
                    bad.endpoint,
                );
            }

            assert.equal((await store.read()).subscriptions.length, 0);
        });

        void it("accepts the push services of Firefox, Windows and Apple", async () => {
            await ready();

            for (const host of [
                "updates.push.services.mozilla.com",
                "wns2-par02p.notify.windows.com",
                "web.push.apple.com",
            ]) {
                await call("subscribe", { subscription: device(host, host) });
            }

            assert.equal((await store.read()).subscriptions.length, 3);
        });

        void it("rejects keys of the wrong size or encoding", async () => {
            await ready();

            const good = device();
            const shortKey = {
                ...good,
                keys: { ...good.keys, p256dh: randomBytes(64).toString("base64url") },
            };
            const compressed = {
                ...good,
                keys: {
                    ...good.keys,
                    p256dh: Buffer.concat([Buffer.from([2]), randomBytes(64)]).toString(
                        "base64url",
                    ),
                },
            };
            const shortAuth = {
                ...good,
                keys: { ...good.keys, auth: randomBytes(15).toString("base64url") },
            };
            const notUrl = { ...good, keys: { ...good.keys, auth: "!!!!" } };

            for (const bad of [
                shortKey,
                compressed,
                shortAuth,
                notUrl,
                { endpoint: good.endpoint },
                null,
            ]) {
                await assert.rejects(call("subscribe", { subscription: bad }), ActionError);
            }
        });

        void it("unsubscribes only the asked device", async () => {
            await ready();

            const one = device("fcm.googleapis.com", "1");
            const two = device("fcm.googleapis.com", "2");

            await call("subscribe", { subscription: one });
            await call("subscribe", { subscription: two });
            await call("unsubscribe", { endpoint: one.endpoint });

            assert.deepEqual(
                (await store.read()).subscriptions.map((item) => item.endpoint),
                [two.endpoint],
            );
            assert.deepEqual(await call("state", { endpoint: two.endpoint }), {
                contact: "mailto:me@example.com",
                ready: true,
                subscribed: true,
            });
            assert.deepEqual(await call("state", { endpoint: one.endpoint }), {
                contact: "mailto:me@example.com",
                ready: true,
                subscribed: false,
            });
        });
    });

    void describe("persistence", () => {
        void it("writes push.json with mode 0600 and keeps keys and devices for a new store", async () => {
            const first = await call("prepare", { contact: "me@example.com" });

            await call("subscribe", { subscription: device() });

            const mode = (await stat(join(dir, "push.json"))).mode & 0o777;
            const again = await new PushStore(dir).read();

            assert.equal(mode, 0o600);
            assert.deepEqual(first, { publicKey: again.vapid?.publicKey });
            assert.equal(again.subscriptions.length, 1);
        });

        void it("makes keys once and reuses them", async () => {
            const one = await call("prepare", { contact: "me@example.com" });
            const two = await call("prepare", { contact: "https://pi.example.com" });

            assert.deepEqual(one, two);
            assert.equal((await store.read()).contact, "https://pi.example.com/");
        });

        void it("serialises concurrent changes", async () => {
            await ready();
            await Promise.all(
                ["1", "2", "3", "4", "5"].map((id) =>
                    call("subscribe", { subscription: device("fcm.googleapis.com", id) }),
                ),
            );

            assert.equal((await store.read()).subscriptions.length, 5);
        });

        void it("serialises changes between two stores of one file", async () => {
            await ready();
            await Promise.all(
                [1, 2, 3, 4, 5, 6].map((id) =>
                    new PushStore(dir).update((file) => ({
                        file: withSubscription(file, device("fcm.googleapis.com", String(id))),
                        result: null,
                    })),
                ),
            );

            assert.equal((await store.read()).subscriptions.length, 6);
        });

        void it("does not replace a file it cannot read", async () => {
            await writeFile(join(dir, "push.json"), "{broken");

            await assert.rejects(call("prepare", { contact: "me@example.com" }));
            assert.equal(await readFile(join(dir, "push.json"), "utf8"), "{broken");
        });
    });

    void describe("sending", () => {
        const sent = async (statuses: Record<string, number | Error>) => {
            await ready();

            for (const id of Object.keys(statuses)) {
                await call("subscribe", { subscription: device("fcm.googleapis.com", id) });
            }

            const calls: string[] = [];
            const transport: Transport = (target, payload) => {
                calls.push(`${target.endpoint}|${payload}`);

                const result = statuses[target.endpoint.split("/").pop() ?? ""];

                return result instanceof Error
                    ? Promise.reject(result)
                    : Promise.resolve(result ?? 201);
            };

            await notifyAll(store, transport, finishedPayload(7, "Fix the login", "/work/app"));

            return {
                calls,
                left: (await store.read()).subscriptions.map(
                    (item) => item.endpoint.split("/").pop() ?? "",
                ),
            };
        };

        void it("removes devices that answer 404 or 410 and keeps the others", async () => {
            const { left, calls } = await sent({
                ok: 201,
                gone: 410,
                missing: 404,
                slow: new Error("timeout"),
                busy: 503,
            });

            assert.equal(calls.length, 5);
            assert.deepEqual(
                left.toSorted((a, b) => a.localeCompare(b)),
                ["busy", "ok", "slow"],
            );
        });

        void it("sends the conversation's title, folder and link", async () => {
            const { calls } = await sent({ one: 201 });
            const payload: unknown = JSON.parse(calls[0]?.split("|")[1] ?? "");

            assert.deepEqual(payload, {
                title: "Fix the login",
                body: "Finished · app",
                url: "/?session=7",
                tag: "session-7",
            });
        });

        void it("sends nothing without setup or devices", async () => {
            let count = 0;

            await notifyAll(
                store,
                () => {
                    count += 1;

                    return Promise.resolve(201);
                },
                "{}",
            );
            await ready();
            await notifyAll(
                store,
                () => {
                    count += 1;

                    return Promise.resolve(201);
                },
                "{}",
            );

            assert.equal(count, 0);
        });
    });

    void describe("finished runs", () => {
        const context = BACKGROUND_CONTEXT;
        const faux = fauxProvider({ models: [{ id: "m1" }] });
        let harness: Harness | undefined;

        afterEach(async () => {
            await harness?.close(context);
            harness = undefined;
        });

        /** One question to a conversation in `/work/app`, answered with `reply`: the pushes it sent. */
        const ask = async (
            reply: AssistantMessage,
            host: Partial<Host> = {},
        ): Promise<string[]> => {
            await ready();
            await call("subscribe", { subscription: device() });

            const sends: string[] = [];
            const models = createModels();
            const registry = createRegistry();

            models.setProvider(faux.provider);
            registry.install(
                pushExtension(
                    testHost({ name: "push", dataDir: dir, ...host }),
                    store,
                    (_device, payload) => {
                        sends.push(payload);

                        return Promise.resolve(201);
                    },
                    0,
                ),
            );
            harness = await Harness.open(
                await openNodeSqliteStorage(join(dir, "state.sqlite")),
                { models, registry },
                context,
            );
            harness.resume();
            faux.setResponses([reply]);

            const conversation = await harness.createConversation(
                {
                    ownership: { kind: "ownerless" },
                    agent: {
                        model: { provider: faux.provider.id, modelId: "m1" },
                        cwd: "/work/app",
                    },
                },
                context,
            );

            await (
                await conversation.submit({ type: "input", content: "hi" }, context)
            ).wait(context);
            // The hook runs after the run's end is published and is never awaited.
            await delay(100);

            return sends;
        };

        void it("sends the conversation's title, folder and link when a run answers", async () => {
            const sends = await ask(fauxAssistantMessage("done"), {
                sessionTitle: () => Promise.resolve("Fix the login"),
            });

            assert.equal(sends.length, 1);

            const payload: unknown = JSON.parse(sends[0] ?? "");

            assert.ok(typeof payload === "object" && payload !== null);
            assert.equal(Reflect.get(payload, "title"), "Fix the login");
            assert.equal(Reflect.get(payload, "body"), "Finished · app");
        });

        void it("sends nothing for an answer cut off by length", async () => {
            assert.deepEqual(await ask(fauxAssistantMessage("do", { stopReason: "length" })), []);
        });

        void it("sends nothing for a run a browser saw end", async () => {
            const sends = await ask(fauxAssistantMessage("done"), {
                sessionSeen: () => Promise.resolve(true),
            });

            assert.deepEqual(sends, []);
        });

        void it("sends nothing while the session is still working", async () => {
            const sends = await ask(fauxAssistantMessage("done"), {
                sessionWorking: () => Promise.resolve(true),
            });

            assert.deepEqual(sends, []);
        });

        void it("sends nothing for a subagent's own turn", async () => {
            const sends = await ask(fauxAssistantMessage("done"), {
                sessionOwner: () => Promise.resolve(1),
            });

            assert.deepEqual(sends, []);
        });
    });
});
