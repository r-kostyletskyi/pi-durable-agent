/** The shape of a result and the limits on it, shared by the three tools. */

import { messageOf } from "../../../shared/guards.ts";

export type Outcome = { text: string; isError: boolean };

/** What the harness keeps of a tool result; the tools declare it, and `finish` stays under it. */
export const OUTPUT_LIMITS = { maxBytes: 50 * 1024, maxLines: 2000 };

/** Longest line of a `grep` match, as in Pi. */
export const MAX_LINE_CHARS = 500;

// Room left under the limits for the notice that `finish` appends.
const BYTES_MARGIN = 512;
const LINES_MARGIN = 4;

const BUDGET = OUTPUT_LIMITS.maxBytes - BYTES_MARGIN;
const ROWS = OUTPUT_LIMITS.maxLines - LINES_MARGIN;

/**
 * Lines gathered while a child is still talking. `add` says when the output limits are passed, so
 * the caller can stop the child: what comes after would be cut by `finish` anyway.
 */
export function collector(): { lines: string[]; add: (line: string) => boolean } {
    const lines: string[] = [];
    let bytes = 0;

    return {
        lines,
        add(line) {
            bytes += Buffer.byteLength(line) + (lines.length > 0 ? 1 : 0);
            lines.push(line);

            return lines.length > ROWS || bytes > BUDGET;
        },
    };
}

export function fail(text: string): Outcome {
    return { text, isError: true };
}

/** A thrown failure as an outcome; an abort says so in Pi's words. */
export function failed(error: unknown, signal: AbortSignal | undefined): Outcome {
    return fail(signal?.aborted === true ? "Operation aborted" : messageOf(error));
}

/**
 * The lines joined, cut from the end when they pass the harness's limits, then the notices in one
 * bracket, as Pi writes them: `[100 matches limit reached. Use limit=200 for more]`.
 */
export function finish(lines: readonly string[], notices: readonly string[]): Outcome {
    const budget = BUDGET;
    const rows = ROWS;
    const kept: string[] = [];
    let bytes = 0;
    let cut: string | undefined;

    for (const line of lines) {
        const size = Buffer.byteLength(line) + (kept.length > 0 ? 1 : 0);

        if (kept.length >= rows) {
            cut = `${OUTPUT_LIMITS.maxLines} lines limit reached`;
            break;
        }

        if (bytes + size > budget) {
            cut = `${OUTPUT_LIMITS.maxBytes / 1024}KB limit reached`;
            break;
        }

        kept.push(line);
        bytes += size;
    }

    const all = cut === undefined ? notices : [...notices, cut];
    const text = kept.join("\n");

    return { text: all.length > 0 ? `${text}\n\n[${all.join(". ")}]` : text, isError: false };
}
