/**
 * `grep`: lines that match a pattern, with file and line number. The parameters, defaults, `rg`
 * arguments and output are Pi's (`pi-coding-agent`'s `grep` tool). The search is `rg`'s, so a
 * pattern is a Rust regular expression, `.gitignore` is read as `git` reads it, and a pattern that
 * would take for ever in a backtracking engine takes linear time and cannot block this process.
 */

import { basename, dirname, sep } from "node:path";

import { findBinary, missing } from "./binaries.ts";
import { MAX_LINE_CHARS, collector, fail, failed, finish, type Outcome } from "./output.ts";
import { insideRepository, kindOf, resolveToCwd } from "./paths.ts";
import { runLines } from "./spawn.ts";

export const DEFAULT_LIMIT = 100;

// More lines of context than any file has; also keeps the number printable for `rg`.
const MAX_CONTEXT = 1_000_000;

export type GrepArgs = {
    pattern: string;
    path?: string | undefined;
    glob?: string | undefined;
    ignoreCase?: boolean | undefined;
    literal?: boolean | undefined;
    context?: number | undefined;
    limit?: number | undefined;
};

type Hit = { kind: "match" | "context"; path: string; line: number; text: string };

// What `rg --max-columns=500 --max-columns-preview` leaves of a line it cut.
const PREVIEW_SUFFIX = " [... omitted end of long line]";
const OMITTED = new Set(["[Omitted long matching line]", "[Omitted long context line]"]);

/**
 * One line of `rg --null --line-number --with-filename` output: `path`, a NUL byte, the line number,
 * `:` for a match or `-` for a context line, then the text. The `--` between groups of context has
 * no NUL, and is `undefined` here.
 */
function parseHit(raw: string): Hit | undefined {
    const split = raw.indexOf("\0");
    const found = split === -1 ? null : /^(\d+)([:-])/.exec(raw.slice(split + 1));

    if (found === null) {
        return undefined;
    }

    const [prefix = "", digits = "", mark = ""] = found;

    return {
        kind: mark === ":" ? "match" : "context",
        path: raw.slice(0, split),
        line: Number(digits),
        text: raw.slice(split + 1 + prefix.length).replace(/\r$/, ""),
    };
}

/** The line to print, and whether `rg` cut it (or the 500 characters here did). */
function shown(text: string): { text: string; cut: boolean } {
    if (text.endsWith(PREVIEW_SUFFIX)) {
        return { text: `${text.slice(0, -PREVIEW_SUFFIX.length)}... [truncated]`, cut: true };
    }

    if (OMITTED.has(text)) {
        return { text, cut: true };
    }

    return text.length <= MAX_LINE_CHARS
        ? { text, cut: false }
        : { text: `${text.slice(0, MAX_LINE_CHARS)}... [truncated]`, cut: true };
}

export async function grep(
    args: GrepArgs,
    cwd: string,
    signal: AbortSignal | undefined,
): Promise<Outcome> {
    try {
        signal?.throwIfAborted();

        const rg = await findBinary(["rg"]);

        if (rg === undefined) {
            return fail(missing("grep", "ripgrep", "rg"));
        }

        const root = resolveToCwd(args.path, cwd);
        const kind = await kindOf(root);

        if (kind === undefined) {
            return fail(`Path not found: ${root}`);
        }

        if (kind === "other") {
            return fail(`Not a file or directory: ${root}`);
        }

        const around = Math.min(MAX_CONTEXT, Math.max(0, Math.floor(args.context ?? 0)));
        const limit = Math.max(1, Math.floor(args.limit ?? DEFAULT_LIMIT));
        // Pi's arguments, except for the output: `--json` cannot cut a long line, so a 150 MB minified
        // line would be read and parsed whole; `--null` plain text with `--max-columns` is cut by
        // `rg` itself. Also: `.git` and `node_modules` are not searched (`--hidden` would enter
        // `.git`), `--context` replaces reading each file again for its context lines, and
        // `--no-require-git` makes a `.gitignore` apply outside a repository. `--name=value` forms
        // keep a value that starts with `-` from being read as an option.
        const rgArgs = [
            "--no-config",
            "--null",
            "--line-number",
            "--with-filename",
            "--no-heading",
            "--color=never",
            "--hidden",
            `--max-columns=${MAX_LINE_CHARS}`,
            "--max-columns-preview",
            "--glob=!.git",
            "--glob=!node_modules",
        ];

        if (!(await insideRepository(kind === "dir" ? root : dirname(root)))) {
            rgArgs.push("--no-require-git");
        }

        if (args.ignoreCase === true) {
            rgArgs.push("--ignore-case");
        }

        if (args.literal === true) {
            rgArgs.push("--fixed-strings");
        }

        if (around > 0) {
            rgArgs.push(`--context=${around}`);
        }

        if (args.glob !== undefined && args.glob !== "") {
            rgArgs.push(`--glob=${args.glob}`);
        }

        // A folder is searched as `.` from inside it, so a glob like `src/*.ts` is read against it, not
        // against wherever the server was started.
        rgArgs.push("--", args.pattern, kind === "dir" ? "." : root);

        const label = (path: string): string =>
            kind === "dir"
                ? path
                      .replace(/^\.[\\/]/, "")
                      .split(sep)
                      .join("/")
                : basename(path);

        const out = collector();
        let found = 0;
        let cut = false;
        // After the last match, only its own trailing context is still wanted.
        let last: { path: string; line: number } | undefined;

        const run = await runLines(
            rg,
            rgArgs,
            signal,
            (raw) => {
                const hit = parseHit(raw);

                if (hit === undefined) {
                    return false;
                }

                if (found >= limit) {
                    const trailing =
                        hit.kind === "context" &&
                        last?.path === hit.path &&
                        hit.line > last.line &&
                        hit.line <= last.line + around;

                    if (!trailing) {
                        return true;
                    }
                }

                const line = shown(hit.text);
                cut = cut || line.cut;

                if (hit.kind === "match") {
                    found += 1;
                    last = { path: hit.path, line: hit.line };
                }

                const full = out.add(
                    hit.kind === "match"
                        ? `${label(hit.path)}:${hit.line}: ${line.text}`
                        : `${label(hit.path)}-${hit.line}- ${line.text}`,
                );

                return full || (found >= limit && around === 0);
            },
            kind === "dir" ? root : undefined,
        );

        if (found === 0 && run.stopped && out.lines.length > 0) {
            // Context before a first match filled the output: the stop was ours, not a failure.
            return finish(out.lines, []);
        }

        if (found === 0) {
            // `rg` exits 1 for no match and 2 for an error, such as a pattern it cannot parse.
            return run.code === 0 || run.code === 1
                ? { text: "No matches found", isError: false }
                : fail(run.stderr.trim() || `ripgrep exited with code ${run.code}`);
        }

        const notices: string[] = [];

        // Exit 2 with matches: some files could not be read, or searched.
        if (!run.stopped && run.code === 2) {
            const problem = run.stderr.trim().split("\n")[0];

            notices.push(`Some files could not be searched${problem ? `: ${problem}` : ""}`);
        }

        if (found >= limit) {
            notices.push(
                `${limit} matches limit reached. Use limit=${limit * 2} for more, or refine pattern`,
            );
        }

        if (cut) {
            notices.push(
                `Some lines truncated to ${MAX_LINE_CHARS} chars. Use read tool to see full lines`,
            );
        }

        return finish(out.lines, notices);
    } catch (error) {
        return failed(error, signal);
    }
}
