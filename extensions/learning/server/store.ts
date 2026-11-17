/** Pending lesson cards, kept per session in `learning.json` in the data folder, written atomically. */
import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { writeJsonFile } from "../../../server/sdk.ts";
import type { Suggestion } from "../refs.ts";
import { parseSuggestion } from "../refs.ts";

type Stored = Record<string, Suggestion[]>;

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

function file(dir: string): string {
    return join(dir, "learning.json");
}

function one(value: unknown): Suggestion[] {
    try {
        return [parseSuggestion(value)];
    } catch {
        return [];
    }
}

/** What the file holds; a missing or broken file is empty, and a card that is wrong is dropped alone. */
async function read(dir: string): Promise<Stored> {
    let parsed: unknown;

    try {
        parsed = JSON.parse(await readFile(file(dir), "utf8"));
    } catch {
        return {};
    }

    const found = isRecord(parsed) ? parsed["suggestions"] : undefined;
    const stored: Stored = {};

    if (!isRecord(found)) {
        return stored;
    }

    for (const [session, list] of Object.entries(found)) {
        const cards = Array.isArray(list) ? list.flatMap(one) : [];

        if (cards.length > 0) {
            stored[session] = cards;
        }
    }

    return stored;
}

/** Changes run one after another, so two cards added at once cannot overwrite each other. */
const queues = new Map<string, Promise<unknown>>();

function exclusive<T>(dir: string, run: () => Promise<T>): Promise<T> {
    const next = (queues.get(dir) ?? Promise.resolve()).then(run);
    const tail = next.catch(() => undefined);

    queues.set(dir, tail);
    void tail.then(() => {
        if (queues.get(dir) === tail) {
            queues.delete(dir);
        }

        return undefined;
    });

    return next;
}

export async function pending(dir: string, session: number): Promise<Suggestion[]> {
    await (queues.get(dir) ?? Promise.resolve());

    return (await read(dir))[String(session)] ?? [];
}

/**
 * Changes one session's cards: `change` gets the current list and returns the new one, or undefined
 * to leave the file alone. Resolves to what `change` returned.
 */
export function update<T extends Suggestion[] | undefined>(
    dir: string,
    session: number,
    change: (current: Suggestion[]) => T,
): Promise<T> {
    return exclusive(dir, async () => {
        const stored = await read(dir);
        const next = change(stored[String(session)] ?? []);

        if (next === undefined) {
            return next;
        }

        if (next.length === 0) {
            delete stored[String(session)];
        } else {
            stored[String(session)] = next;
        }

        await writeJsonFile(file(dir), { suggestions: stored });

        return next;
    });
}
