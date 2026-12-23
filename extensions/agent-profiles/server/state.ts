/** `agent-profiles.json` in the data directory: each session's profile, and the formats turned off. */

import { join } from "node:path";

import { readJsonFile, serialize, writeJsonFile } from "../../../server/sdk.ts";
import { isRecord } from "../../../shared/guards.ts";

export type State = {
    /** Session id to profile id. */
    readonly sessions: Readonly<Record<string, string>>;
    readonly disabled: readonly string[];
};

const FILE = "agent-profiles.json";

/** The state as last saved; `loadState` fills it when the extension installs. */
let stored: State = { sessions: {}, disabled: [] };

export const currentState = (): State => stored;

export async function loadState(dir: string): Promise<void> {
    const raw = await readJsonFile(join(dir, FILE));
    const sessions = isRecord(raw) && isRecord(raw["sessions"]) ? raw["sessions"] : {};
    const disabled = isRecord(raw) && Array.isArray(raw["disabled"]) ? raw["disabled"] : [];

    stored = {
        sessions: Object.fromEntries(
            Object.entries(sessions).filter(
                (entry): entry is [string, string] => typeof entry[1] === "string",
            ),
        ),
        disabled: disabled.filter((each): each is string => typeof each === "string"),
    };
}

/** Saves `edit` of the current state, one change after another. A failed save keeps the old state. */
export function changeState(dir: string, edit: (state: State) => State): Promise<State> {
    const file = join(dir, FILE);

    return serialize(file, async () => {
        const next = edit(stored);

        await writeJsonFile(file, next);
        stored = next;

        return next;
    });
}
