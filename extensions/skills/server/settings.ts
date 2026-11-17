import { readFile } from "node:fs/promises";
import { join } from "node:path";

import { writeJsonFile } from "../../../server/sdk.ts";
import { isMode } from "../refs.ts";
import type { SkillMode } from "../refs.ts";

/** The modes the owner chose, by skill name. A skill with no entry is at its default. */
export type Modes = Record<string, SkillMode>;

function file(dir: string): string {
    return join(dir, "skills.json");
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

/**
 * What the file holds, name by name: a missing or broken file gives no choices, and an entry whose
 * value is not a mode is ignored, so a hand-made typo costs one skill and not the file.
 */
export async function readModes(dir: string): Promise<Modes> {
    let parsed: unknown;

    try {
        parsed = JSON.parse(await readFile(file(dir), "utf8"));
    } catch {
        return {};
    }

    const found = isRecord(parsed) ? parsed["modes"] : undefined;
    const modes: Modes = {};

    if (isRecord(found)) {
        for (const [name, value] of Object.entries(found)) {
            if (name !== "" && isMode(value)) {
                modes[name] = value;
            }
        }
    }

    return modes;
}

/**
 * Chooses a skill's mode, or removes the choice when it is the skill's default, so the file holds
 * only what differs. Throws a message that names what is wrong; the file is then as it was.
 */
export async function writeMode(
    dir: string,
    name: unknown,
    mode: unknown,
    defaultMode: SkillMode | undefined,
): Promise<void> {
    if (typeof name !== "string" || name.trim() === "") {
        throw new Error("name must be a non-empty string");
    }

    if (!isMode(mode)) {
        throw new Error("mode must be manual, auto or always");
    }

    const modes = await readModes(dir);

    if (mode === defaultMode) {
        delete modes[name];
    } else {
        modes[name] = mode;
    }

    await writeJsonFile(file(dir), { modes });
}
