/**
 * Web Push: a notification on your devices when Pi finishes a turn. It names the conversation and the
 * link opens the conversation. Needs a secure context (HTTPS or localhost) and a production build for the worker.
 */

import { setTimeout as delay } from "node:timers/promises";

import {
    AgentDoc,
    defineExtension,
    type Extension,
    GenerationTask,
    hook,
} from "@earendil-works/pi-durable";
import { generateVAPIDKeys } from "web-push";

import { ActionError, type Action, type Host } from "../../server/sdk.ts";
import { normalizeContact } from "./refs.ts";
import { finishedPayload, notifyAll, sendWithWebPush, type Transport } from "./server/send.ts";
import { PushStore, withoutEndpoints, withSubscription } from "./server/store.ts";
import { validateEndpoint, validateSubscription } from "./server/subscription.ts";

export const meta = {
    title: "Push notifications",
    description: "Sends a notification to your devices when Pi finishes an answer.",
};

function argOf(args: unknown, name: string): unknown {
    return typeof args === "object" && args !== null ? Reflect.get(args, name) : undefined;
}

/** The actions, over a store. Exported so tests can use a store in a temporary folder. */
export function pushActions(store: PushStore): Record<string, Action> {
    return {
        async state({ args }) {
            const endpoint = argOf(args, "endpoint");
            const file = await store.read();

            return {
                contact: file.contact,
                ready: file.vapid !== null,
                subscribed:
                    typeof endpoint === "string" &&
                    file.subscriptions.some((device) => device.endpoint === endpoint),
            };
        },

        async prepare({ args }) {
            let contact: string;

            try {
                contact = normalizeContact(argOf(args, "contact"));
            } catch (error) {
                throw new ActionError(error instanceof Error ? error.message : "bad contact");
            }

            return await store.update((file) => {
                const vapid = file.vapid ?? generateVAPIDKeys();

                return {
                    file: { ...file, contact, vapid },
                    result: { publicKey: vapid.publicKey },
                };
            });
        },

        async subscribe({ args }) {
            const subscription = validateSubscription(argOf(args, "subscription"));

            await store.update((file) => {
                if (file.vapid === null || file.contact === null) {
                    throw new ActionError("set the contact before subscribing");
                }

                return { file: withSubscription(file, subscription), result: null };
            });

            return { done: true };
        },

        async unsubscribe({ args }) {
            const endpoint = validateEndpoint(argOf(args, "endpoint"));

            await store.update((file) => ({
                file: withoutEndpoints(file, new Set([endpoint])),
                result: null,
            }));

            return { done: true };
        },
    };
}

export const actions = (host: Host): Record<string, Action> =>
    pushActions(new PushStore(host.dataDir));

/**
 * How long a finished turn waits for a browser to say it was seen. A browser on that session, visible
 * and focused, says so within a moment of the end, so a device in use is not pinged about it. The
 * wait also lets a subagent's report start the parent's next turn before its end is judged.
 */
const SEEN_WAIT_MS = 5000;

/** Sends a push when a run ends with a final answer, unless someone saw it end or the session works on. */
export function pushExtension(
    host: Host,
    store: PushStore,
    transport: Transport,
    seenWaitMs = SEEN_WAIT_MS,
): Extension {
    return defineExtension({
        name: host.name,
        hooks: [
            hook(GenerationTask, {
                onRunEnd: async (end, api, context) => {
                    // Errors, aborts and tool-only rounds send nothing.
                    if (end.kind !== "answered" || end.reason !== "answer") {
                        return;
                    }

                    const answer = (await api.entry(end.answer, context))?.model?.[0];

                    // An answer cut off by length is not a finished one.
                    if (answer?.role !== "assistant" || answer.stopReason !== "stop") {
                        return;
                    }

                    const session = Number(api.conversationId);

                    // A subagent's own turn is not news: its owner reports when the whole job is done.
                    if ((await host.sessionOwner(session)) !== undefined) {
                        return;
                    }

                    const cwd = (await api.snapshot(AgentDoc, api.conversationId, context))?.cwd;

                    await delay(seenWaitMs);

                    if ((await host.sessionSeen(session)) || (await host.sessionWorking(session))) {
                        return;
                    }

                    const title = await host.sessionTitle(session);

                    await notifyAll(store, transport, finishedPayload(session, title, cwd ?? null));
                },
            }),
        ],
    });
}

export default function push(host: Host) {
    return pushExtension(host, new PushStore(host.dataDir), sendWithWebPush);
}
