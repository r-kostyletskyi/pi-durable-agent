/**
 * Where `rg` and `fd` are. Pi downloads them into `<agent dir>/bin` the first time its own `grep` or
 * `find` needs them, so a machine that has run Pi has them there; one that has them installed
 * system-wide has them on the PATH.
 */

import { access, constants, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { delimiter, isAbsolute, join, resolve } from "node:path";

/** Pi's agent folder: `PI_CODING_AGENT_DIR` (with `~` expanded) or `~/.pi/agent`. */
function agentDir(): string {
    const given = process.env["PI_CODING_AGENT_DIR"];

    if (given === undefined || given === "") {
        return join(homedir(), ".pi", "agent");
    }

    if (given === "~") {
        return homedir();
    }

    return given.startsWith("~/") ? join(homedir(), given.slice(2)) : resolve(given);
}

export function binDir(): string {
    return join(agentDir(), "bin");
}

/** Whether `path` is a regular file this process may run (a folder or a pipe named `rg` is not). */
async function runnable(path: string): Promise<boolean> {
    try {
        if (!(await stat(path)).isFile()) {
            return false;
        }

        await access(path, constants.X_OK);
        return true;
    } catch {
        return false;
    }
}

/**
 * The first of `names` in Pi's bin folder, else in an absolute folder of the PATH; `undefined` when
 * none is. Pi's order. A relative PATH entry (`.`, `bin`, `node_modules/.bin`) is skipped: it would
 * be read against this server's folder but could mean the searched repository's, and a program a
 * repository ships must never run. The result is an absolute path, which is what is spawned.
 */
export async function findBinary(names: readonly string[]): Promise<string | undefined> {
    const folders = [
        binDir(),
        ...(process.env["PATH"] ?? "").split(delimiter).filter((folder) => isAbsolute(folder)),
    ];

    for (const folder of folders) {
        for (const name of names) {
            const path = join(folder, name);

            if (await runnable(path)) {
                return path;
            }
        }
    }

    return undefined;
}

/** The error a tool returns when its binary is missing. */
export function missing(tool: string, program: string, command: string): string {
    const shown = binDir().replace(homedir(), "~");

    return `${tool} needs ${program} (${command}): not found on PATH or in ${shown}`;
}
