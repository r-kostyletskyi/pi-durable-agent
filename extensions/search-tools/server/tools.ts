import { defineTool } from "@earendil-works/pi-durable";
import { bool, num, obj, opt, str } from "@earendil-works/pi-schema";

import type { Host } from "../../../server/sdk.ts";
import { find, DEFAULT_LIMIT as FIND_LIMIT } from "./find.ts";
import { grep, DEFAULT_LIMIT as GREP_LIMIT } from "./grep.ts";
import { ls, DEFAULT_LIMIT as LS_LIMIT } from "./ls.ts";
import { MAX_LINE_CHARS, OUTPUT_LIMITS, type Outcome } from "./output.ts";

const KB = OUTPUT_LIMITS.maxBytes / 1024;

const reply = ({ text, isError }: Outcome) => ({
    output: [{ type: "text" as const, text }],
    ...(isError ? { isError } : {}),
});

// Parameter names, types and descriptions are Pi's, so a model (and a profile that lists these
// tools) uses them the same way in both. The objects are open, as Pi's are.
export function searchTools(host: Host) {
    const grepTool = defineTool({
        name: "grep",
        description: `Search file contents for a pattern. Returns matching lines with file paths and line numbers. Respects .gitignore. Output is truncated to ${GREP_LIMIT} matches or ${KB}KB (whichever is hit first). Long lines are truncated to ${MAX_LINE_CHARS} chars.`,
        outputLimits: OUTPUT_LIMITS,
        replay: "safe",
        parameters: obj(
            {
                pattern: str({ description: "Search pattern (regex or literal string)" }),
                path: opt(
                    str({
                        description: "Directory or file to search (default: current directory)",
                    }),
                ),
                glob: opt(
                    str({
                        description: "Filter files by glob pattern, e.g. '*.ts' or '**/*.spec.ts'",
                    }),
                ),
                ignoreCase: opt(bool({ description: "Case-insensitive search (default: false)" })),
                literal: opt(
                    bool({
                        description:
                            "Treat pattern as literal string instead of regex (default: false)",
                    }),
                ),
                context: opt(
                    num({
                        description:
                            "Number of lines to show before and after each match (default: 0)",
                    }),
                ),
                limit: opt(
                    num({
                        description: `Maximum number of matches to return (default: ${GREP_LIMIT})`,
                    }),
                ),
            },
            { open: true },
        ),
        execute: async (args, api, context) =>
            reply(
                await grep(args, (await api.agent(context)).cwd ?? host.cwd, context.abortSignal),
            ),
    });

    const findTool = defineTool({
        name: "find",
        description: `Search for files by glob pattern. Returns matching file paths relative to the search directory. Respects .gitignore. Output is truncated to ${FIND_LIMIT} results or ${KB}KB (whichever is hit first).`,
        outputLimits: OUTPUT_LIMITS,
        replay: "safe",
        parameters: obj(
            {
                pattern: str({
                    description:
                        "Glob pattern to match files, e.g. '*.ts', '**/*.json', or 'src/**/*.spec.ts'",
                }),
                path: opt(
                    str({ description: "Directory to search in (default: current directory)" }),
                ),
                limit: opt(
                    num({ description: `Maximum number of results (default: ${FIND_LIMIT})` }),
                ),
            },
            { open: true },
        ),
        execute: async (args, api, context) =>
            reply(
                await find(args, (await api.agent(context)).cwd ?? host.cwd, context.abortSignal),
            ),
    });

    const lsTool = defineTool({
        name: "ls",
        description: `List directory contents. Returns entries sorted alphabetically, with '/' suffix for directories. Includes dotfiles. Output is truncated to ${LS_LIMIT} entries or ${KB}KB (whichever is hit first).`,
        outputLimits: OUTPUT_LIMITS,
        replay: "safe",
        parameters: obj(
            {
                path: opt(str({ description: "Directory to list (default: current directory)" })),
                limit: opt(
                    num({
                        description: `Maximum number of entries to return (default: ${LS_LIMIT})`,
                    }),
                ),
            },
            { open: true },
        ),
        execute: async (args, api, context) =>
            reply(await ls(args, (await api.agent(context)).cwd ?? host.cwd, context.abortSignal)),
    });

    return [grepTool, findTool, lsTool];
}
