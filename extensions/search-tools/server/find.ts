/**
 * `find`: files and folders whose path matches a glob, relative to the search folder. The
 * parameters, defaults, `fd` arguments and output are Pi's `find` tool. The search is `fd`'s, in a
 * child process, so a big tree cannot block this one.
 */

import { isAbsolute, relative, sep } from "node:path";

import { findBinary, missing } from "./binaries.ts";
import { collector, fail, failed, finish, type Outcome } from "./output.ts";
import { insideRepository, kindOf, resolveToCwd } from "./paths.ts";
import { runLines } from "./spawn.ts";

export const DEFAULT_LIMIT = 1000;

export type FindArgs = {
    pattern: string;
    path?: string | undefined;
    limit?: number | undefined;
};

/** A result path below `root` with `/` separators, and a `/` after a folder, as `fd` prints it. */
function relativize(line: string, root: string): string {
    const folder = line.endsWith(sep) || line.endsWith("/");
    const rel = isAbsolute(line) ? relative(root, line) : line;
    const posix = sep === "/" ? rel : rel.split(sep).join("/");

    return folder && !posix.endsWith("/") ? `${posix}/` : posix;
}

export async function find(
    args: FindArgs,
    cwd: string,
    signal: AbortSignal | undefined,
): Promise<Outcome> {
    try {
        signal?.throwIfAborted();

        const fd = await findBinary(["fd", "fdfind"]);

        if (fd === undefined) {
            return fail(missing("find", "fd", "fd"));
        }

        const root = resolveToCwd(args.path, cwd);
        const kind = await kindOf(root);

        if (kind === undefined) {
            return fail(`Path not found: ${root}`);
        }

        if (kind !== "dir") {
            return fail(`Not a directory: ${root}`);
        }

        const limit = Math.max(1, Math.floor(args.limit ?? DEFAULT_LIMIT));
        // Pi's arguments, plus: `.git` and `node_modules` are not searched (`--hidden` would enter `.git`).
        const fdArgs = [
            "--glob",
            "--color=never",
            "--hidden",
            "--exclude",
            ".git",
            "--exclude",
            "node_modules",
        ];

        if (!(await insideRepository(root))) {
            fdArgs.push("--no-require-git");
        }

        fdArgs.push("--max-results", String(limit));

        let pattern = args.pattern;

        if (pattern.includes("/")) {
            fdArgs.push("--full-path");

            if (!pattern.startsWith("/") && !pattern.startsWith("**/") && pattern !== "**") {
                pattern = `**/${pattern}`;
            }
        }

        fdArgs.push("--", pattern, root);

        const out = collector();
        let count = 0;

        const run = await runLines(fd, fdArgs, signal, (raw) => {
            const line = raw.replace(/\r$/, "").trim();

            if (line === "") {
                return false;
            }

            count += 1;

            return out.add(relativize(line, root)) || count >= limit;
        });

        if (count === 0) {
            return run.code === 0
                ? { text: "No files found matching pattern", isError: false }
                : fail(run.stderr.trim() || `fd exited with code ${run.code}`);
        }

        return finish(
            out.lines,
            count >= limit
                ? [
                      `${limit} results limit reached. Use limit=${limit * 2} for more, or refine pattern`,
                  ]
                : [],
        );
    } catch (error) {
        return failed(error, signal);
    }
}
