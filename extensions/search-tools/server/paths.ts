import { stat } from "node:fs/promises";
import { homedir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";

/**
 * A path as the model wrote it, against the conversation's folder. As in Pi: a leading `@` is
 * dropped, `~` is the home folder, and a path outside the folder is allowed (Pi's tools do not fence
 * it, and `bash` here would reach it anyway).
 */
export function resolveToCwd(input: string | undefined, cwd: string): string {
    let path = (input ?? "").trim().replace(/^@/, "");

    if (path === "~") {
        path = homedir();
    } else if (path.startsWith("~/")) {
        path = resolve(homedir(), path.slice(2));
    }

    return isAbsolute(path) ? resolve(path) : resolve(cwd, path === "" ? "." : path);
}

/**
 * What `path` is, or `undefined` when it does not exist or cannot be read. A pipe, a socket or a
 * device is `other`: opening one can block for ever, so no tool opens it.
 */
export async function kindOf(path: string): Promise<"dir" | "file" | "other" | undefined> {
    try {
        const found = await stat(path);

        return found.isDirectory() ? "dir" : found.isFile() ? "file" : "other";
    } catch {
        return undefined;
    }
}

/** Whether `.git` is in `start` or a folder above it, which is what makes `rg` and `fd` read `.gitignore`. */
export async function insideRepository(start: string): Promise<boolean> {
    for (let current = start; ; current = dirname(current)) {
        if ((await kindOf(join(current, ".git"))) !== undefined) {
            return true;
        }

        if (dirname(current) === current) {
            return false;
        }
    }
}
