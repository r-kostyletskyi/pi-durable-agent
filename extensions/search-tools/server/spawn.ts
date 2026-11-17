/**
 * A child process read line by line. The search itself runs in `rg` or `fd`, outside this process,
 * so a pathological pattern or a huge tree cannot block the server's event loop, and an abort is a
 * kill. The caller sees each line of stdout and says when it has enough; the child is killed then,
 * so nothing is buffered beyond what the caller keeps. A line is only as long as the program prints
 * it: `grep` tells `rg` to cut long lines (`--max-columns`), so none is read whole.
 */

import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

const STDERR_BYTES = 4096;

/** How long a child gets to leave after SIGTERM before it is killed outright. */
const GRACE_MS = 2000;

export type Run = {
    code: number | null;
    /** The start of what the child wrote to stderr. */
    stderr: string;
    /** Whether `onLine` ended the run, as opposed to the child finishing. */
    stopped: boolean;
};

/**
 * Runs `bin` (an absolute path), calling `onLine` for each line it prints until it returns `true`.
 * Rejects when the program cannot start, and with the signal's reason as soon as `signal` aborts:
 * the child gets SIGTERM, and SIGKILL if it is still there after a grace period.
 */
export async function runLines(
    bin: string,
    args: readonly string[],
    signal: AbortSignal | undefined,
    onLine: (line: string) => boolean,
    cwd?: string,
): Promise<Run> {
    signal?.throwIfAborted();

    return await new Promise<Run>((resolve, reject) => {
        const child = spawn(bin, args, {
            stdio: ["ignore", "pipe", "pipe"],
            ...(cwd === undefined ? {} : { cwd }),
        });
        const lines = createInterface({ input: child.stdout });
        let stderr = "";
        let stopped = false;
        let settled = false;
        let closed = false;
        let timer: NodeJS.Timeout | undefined;

        const settle = (finish: () => void) => {
            if (!settled) {
                settled = true;
                signal?.removeEventListener("abort", onAbort);
                lines.close();
                finish();
            }
        };

        const stop = () => {
            if (closed || timer !== undefined) {
                return;
            }

            child.kill("SIGTERM");
            timer = setTimeout(() => {
                if (!closed) {
                    child.kill("SIGKILL");
                }
            }, GRACE_MS);
            timer.unref();
        };

        function onAbort() {
            stop();
            settle(() => {
                reject(
                    signal?.reason instanceof Error
                        ? signal.reason
                        : new Error("Operation aborted"),
                );
            });
        }

        signal?.addEventListener("abort", onAbort, { once: true });

        child.stderr.on("data", (chunk: Buffer) => {
            if (stderr.length < STDERR_BYTES) {
                stderr += chunk.toString().slice(0, STDERR_BYTES - stderr.length);
            }
        });

        lines.on("line", (line) => {
            if (!stopped && !settled && onLine(line)) {
                stopped = true;
                stop();
            }
        });

        child.on("error", (error) => {
            closed = true;
            clearTimeout(timer);
            settle(() => {
                reject(error);
            });
        });

        child.on("close", (code) => {
            closed = true;
            clearTimeout(timer);
            settle(() => {
                resolve({ code, stderr, stopped });
            });
        });
    });
}
