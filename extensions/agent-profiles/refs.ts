/** What the picker and the settings switches read and write. Browser-safe. */
import { actionRef } from "../../shared/extension-api.ts";
import { isRecord } from "../../shared/guards.ts";

/** `id` is `<source>:<name>`, so two formats may hold an agent of the same name. */
export type ProfileInfo = { id: string; name: string; description: string; source: string };

/** A session's choice and what it can choose from. `active` may name a profile no longer listed. */
export type Listing = { active: string | null; profiles: ProfileInfo[] };

export type SourceInfo = { name: string; title: string; description: string; on: boolean };

const isString = (value: unknown): value is string => typeof value === "string";

function parseListing(value: unknown): Listing {
    const active = isRecord(value) ? value["active"] : undefined;
    const profiles = isRecord(value) ? value["profiles"] : undefined;

    if (
        (active === null || isString(active)) &&
        Array.isArray(profiles) &&
        profiles.every(
            (each) =>
                isRecord(each) &&
                isString(each["id"]) &&
                isString(each["name"]) &&
                isString(each["description"]) &&
                isString(each["source"]),
        )
    ) {
        // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- every field was checked above
        return { active, profiles: profiles as ProfileInfo[] };
    }

    throw new Error("Invalid agent profile listing");
}

function parseSources(value: unknown): SourceInfo[] {
    if (
        Array.isArray(value) &&
        value.every(
            (each) =>
                isRecord(each) &&
                isString(each["name"]) &&
                isString(each["title"]) &&
                isString(each["description"]) &&
                typeof each["on"] === "boolean",
        )
    ) {
        // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- every field was checked above
        return value as SourceInfo[];
    }

    throw new Error("Invalid agent profile sources");
}

/** The session's profile and every profile of the sources that are on. */
export const list = actionRef<undefined, Listing>("agent-profiles", "list", parseListing);
/** `{ id }` sets the session's profile; `null` goes back to none. Returns the new listing. */
export const select = actionRef<{ id: string | null }, Listing>(
    "agent-profiles",
    "select",
    parseListing,
);
/** Every format this extension reads, and whether it is on. */
export const sources = actionRef<undefined, SourceInfo[]>(
    "agent-profiles",
    "sources",
    parseSources,
);
/** `{ name, on }` turns a format on or off for every session. Returns every format. */
export const setSource = actionRef<{ name: string; on: boolean }, SourceInfo[]>(
    "agent-profiles",
    "setSource",
    parseSources,
);
