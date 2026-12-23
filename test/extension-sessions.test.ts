/**
 * A request an extension sends on a session's model (a keep-warm refresh, a title) is spent for that
 * session: its usage lands in the session's `pi.usage`, beside its turns', so the spend line counts it.
 */

import assert from "node:assert/strict";
import { it } from "node:test";

import { BACKGROUND_CONTEXT as context } from "@earendil-works/chord/context";
import { createModels, fauxAssistantMessage, fauxProvider } from "@earendil-works/pi-ai";
import type { ModelRuntime } from "@earendil-works/pi-coding-agent";
import { createRegistry, Harness, MemoryStorage, UsageDoc } from "@earendil-works/pi-durable";

import { extensionSessions } from "../server/extension-sessions.ts";
import type { Sessions } from "../server/sessions.ts";

void it("adds a request sent through a session to the session's pi.usage", async () => {
    const models = createModels();
    const faux = fauxProvider({ models: [{ id: "m1" }] });

    models.setProvider(faux.provider);
    faux.setResponses([fauxAssistantMessage("ok")]);

    const harness = await Harness.open(
        new MemoryStorage(),
        { models, registry: createRegistry() },
        context,
    );

    try {
        const conversation = await harness.createConversation(
            {
                ownership: { kind: "ownerless" },
                agent: { model: { provider: faux.provider.id, modelId: "m1" } },
            },
            context,
        );
        const opened = { id: conversation.id, conversation, newestSent: 0, watched: false };
        const sessions = extensionSessions({
            // Stand-ins: only `open`, `getModel` and `streamSimple` are read, and these have them.
            // oxlint-disable-next-line typescript/no-unsafe-type-assertion
            sessions: () => ({ open: () => Promise.resolve(opened) }) as unknown as Sessions,
            // oxlint-disable-next-line typescript/no-unsafe-type-assertion
            runtime: () => models as unknown as ModelRuntime,
            harness: () => harness,
        });
        const request = await sessions.request(Number(conversation.id));

        assert.ok(request);

        const answer = await request.send(request.messages, AbortSignal.timeout(5000));
        const usage = await harness.snapshot(UsageDoc, conversation.id, context);

        assert.deepEqual(usage?.models[`${faux.provider.id}/m1`], answer.usage);
    } finally {
        await harness.close(context);
    }
});
