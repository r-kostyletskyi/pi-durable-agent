// A test-only extension: a faux model that reads `wide.png` from the session's folder, then answers.
import { fauxAssistantMessage, fauxProvider, fauxToolCall } from "@earendil-works/pi-ai";

import type { Host } from "../../server/sdk.ts";

export default function fauxReadImageModel(host: Host): void {
    const faux = fauxProvider({
        provider: "fx",
        models: [{ id: "m1", input: ["text", "image"], contextWindow: 200_000 }],
    });

    faux.setResponses([
        () =>
            Promise.resolve(
                fauxAssistantMessage(fauxToolCall("read", { path: "wide.png" }), {
                    stopReason: "toolUse",
                }),
            ),
        () => Promise.resolve(fauxAssistantMessage("seen")),
    ]);
    host.registerModelProvider(faux.provider);
}
