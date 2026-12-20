/**
 * The layout is worked out in `shared/`: web draws it there, and the `view` action hands the same answer to a client
 * that cannot run it, the native one.
 */

import { defineExtension } from "@earendil-works/pi-durable";

import { type Action, ActionError, type Host } from "../../server/sdk.ts";
import { commandView } from "./shared/view.ts";

export const meta = {
    title: "Bash view",
    description:
        "A bash call's command as written, laid out one statement and chain part per line, or as a row per command with its icon.",
};

export default function bashView(host: Host) {
    return defineExtension({ name: host.name });
}

export const actions: Record<string, Action> = {
    view: ({ args }) => {
        const command: unknown =
            typeof args === "object" && args !== null ? Reflect.get(args, "command") : undefined;

        if (typeof command !== "string") {
            throw new ActionError("args must be { command: string }");
        }

        return commandView(command);
    },
};
