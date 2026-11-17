/**
 * The owner's standing instructions and an optional personal development plan, as one system prompt
 * section. Top-level sessions only: a subagent's conversation never gets it, so a worker that has a
 * narrow job does not pay for it. The file is read on every prompt build, so an edit in Settings
 * applies to the next request.
 */
import { defineExtension, section } from "@earendil-works/pi-durable";

import { type Action, ActionError, type Host } from "../../server/sdk.ts";
import { localDate, parseConfig } from "./refs.ts";
import type { PersonalConfig } from "./refs.ts";
import { compose } from "./server/prompt.ts";
import { readConfig, writeConfig } from "./server/settings.ts";

export const meta = {
    title: "Personal",
    description:
        "Adds your standing instructions and an optional learning plan (PDP) to the system prompt of every top-level session.",
};

export default function personal(host: Host) {
    return defineExtension({
        name: host.name,
        sections: [
            section("personal", async (input) => {
                // A subagent's conversation has an owner; a session a person started has none.
                if ((await host.sessionOwner(Number(input.conversationId))) !== undefined) {
                    return undefined;
                }

                return compose(await readConfig(host.dataDir), localDate(new Date()));
            }),
        ],
    });
}

export const actions = (host: Host): Record<string, Action> => ({
    get: () => readConfig(host.dataDir),
    set: async ({ args }) => {
        let config: PersonalConfig;

        try {
            config = parseConfig(args);
        } catch (error) {
            throw new ActionError(error instanceof Error ? error.message : "invalid settings");
        }

        await writeConfig(host.dataDir, config);

        return config;
    },
});
