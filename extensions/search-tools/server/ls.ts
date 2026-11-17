/**
 * `ls`: a folder's entries, sorted ignoring case, with `/` after folders and dotfiles included. The
 * parameters, the defaults and the output are Pi's `ls` tool. Nothing is hidden: `.gitignore` and
 * `node_modules` are for searching, and a listing is where one looks at them.
 */

import { readdir, stat } from "node:fs/promises";
import { join } from "node:path";

import { messageOf } from "../../../shared/guards.ts";
import { fail, failed, finish, type Outcome } from "./output.ts";
import { kindOf, resolveToCwd } from "./paths.ts";

export const DEFAULT_LIMIT = 500;

export type LsArgs = {
    path?: string | undefined;
    limit?: number | undefined;
};

export async function ls(
    args: LsArgs,
    cwd: string,
    signal: AbortSignal | undefined,
): Promise<Outcome> {
    try {
        signal?.throwIfAborted();

        const dir = resolveToCwd(args.path, cwd);
        const kind = await kindOf(dir);

        if (kind === undefined) {
            return fail(`Path not found: ${dir}`);
        }

        if (kind !== "dir") {
            return fail(`Not a directory: ${dir}`);
        }

        let names: string[];

        try {
            names = await readdir(dir);
        } catch (error) {
            return fail(`Cannot read directory: ${messageOf(error)}`);
        }

        names.sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));

        const limit = Math.max(1, Math.floor(args.limit ?? DEFAULT_LIMIT));
        const listed: string[] = [];
        let limited = false;

        for (const name of names) {
            signal?.throwIfAborted();

            if (listed.length >= limit) {
                limited = true;
                break;
            }

            try {
                // `stat`, not `lstat`: a link to a folder is listed as one, a broken link is skipped.
                listed.push((await stat(join(dir, name))).isDirectory() ? `${name}/` : name);
            } catch {
                continue;
            }
        }

        if (listed.length === 0) {
            return { text: "(empty directory)", isError: false };
        }

        return finish(
            listed,
            limited ? [`${limit} entries limit reached. Use limit=${limit * 2} for more`] : [],
        );
    } catch (error) {
        return failed(error, signal);
    }
}
