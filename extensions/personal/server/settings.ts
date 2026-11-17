import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { writeJsonFile } from "../../../server/sdk.ts";
import { DEFAULT_GUIDANCE, defaultConfig, parseTopic } from "../refs.ts";
import type { PdpTopic, PersonalConfig } from "../refs.ts";

function file(dir: string): string {
    return join(dir, "personal.json");
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

function topicOrNothing(value: unknown): PdpTopic[] {
    try {
        return [parseTopic(value, "topic")];
    } catch {
        return [];
    }
}

/**
 * What the file holds, field by field: a missing or broken file, or a field that is not what it
 * should be, gives that field's default, so a hand-made typo costs one field and not the file.
 */
export async function readConfig(dir: string): Promise<PersonalConfig> {
    let parsed: unknown;

    try {
        parsed = JSON.parse(await readFile(file(dir), "utf8"));
    } catch {
        return defaultConfig();
    }

    if (!isRecord(parsed)) {
        return defaultConfig();
    }

    const instructions: unknown = parsed["instructions"];
    const pdp: unknown = parsed["pdp"];
    const found = isRecord(pdp) ? pdp : {};
    const enabled: unknown = found["enabled"];
    const guidance: unknown = found["guidance"];
    const topics: unknown = found["topics"];

    return {
        instructions: typeof instructions === "string" ? instructions : "",
        pdp: {
            enabled: enabled === true,
            guidance: typeof guidance === "string" ? guidance : DEFAULT_GUIDANCE,
            topics: Array.isArray(topics) ? topics.flatMap(topicOrNothing) : [],
        },
    };
}

/** Atomically replaces the file; `config` has been through `parseConfig`. */
export async function writeConfig(dir: string, config: PersonalConfig): Promise<void> {
    await writeJsonFile(file(dir), config);
}
