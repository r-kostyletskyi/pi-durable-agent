/**
 * The OmniVoice worker: a Python process under `uv`, started at the first use and stopped after it
 * has been idle, so the model holds no memory while nobody listens.
 */

import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { join } from "node:path";
import { createInterface } from "node:readline";

import { isRecord } from "../../../shared/guards.ts";

const WORKER = join(import.meta.dirname, "worker.py");
const VOICE = join(import.meta.dirname, "..", "assets", "voice.wav");
const VOICE_TEXT = "Привіт! Я переглянув твій код і знайшов дві проблеми.";
/** About 2 GB while loaded, up to 5 GB while speaking: it goes after this long without a request. */
const IDLE_MS = 10 * 60_000;
// shortcut: uv builds and caches this environment on the first start (minutes), and the model downloads
// once (~2 GB); a settings field for another Python comes when someone runs it without uv.
const ARGS = [
    "run",
    "--no-project",
    "--python",
    "3.12",
    "--with",
    "mlx-audio==0.6.10",
    "--with",
    "soundfile",
    "python",
    WORKER,
    VOICE,
    VOICE_TEXT,
];

type Waiting = { resolve: (wav: Buffer) => void; reject: (error: Error) => void };
type Worker = { process: ChildProcessWithoutNullStreams; waiting: Map<number, Waiting> };

/** The last line a failing worker wrote, which for Python is the exception. */
function lastLine(text: string): string {
    return text.trim().split("\n").at(-1)?.trim() ?? "";
}

export class Voice {
    #worker: Worker | null = null;
    #ready: Promise<void> | null = null;
    #next = 0;
    #idle: NodeJS.Timeout | undefined;

    /** Starts the worker if it is not running; resolves once its model is loaded. */
    ready(): Promise<void> {
        clearTimeout(this.#idle);
        this.#ready ??= this.#start();

        return this.#ready;
    }

    /** One piece of text as a 16-bit WAV, ending in a short pause. Requests are answered in the order they came. */
    async speak(text: string, language: string): Promise<Buffer> {
        await this.ready();

        const worker = this.#worker;

        if (worker === null) {
            throw new Error("The voice model stopped.");
        }

        const id = this.#next++;

        try {
            return await new Promise<Buffer>((resolve, reject) => {
                worker.waiting.set(id, { resolve, reject });
                worker.process.stdin.write(`${JSON.stringify({ id, text, language })}\n`);
            });
        } finally {
            this.rest();
        }
    }

    /** Starts the idle countdown, unless a request still waits for its audio. */
    rest(): void {
        clearTimeout(this.#idle);

        if (this.#worker === null || this.#worker.waiting.size > 0) {
            return;
        }

        this.#idle = setTimeout(() => {
            this.stop();
        }, IDLE_MS);
        this.#idle.unref();
    }

    stop(): void {
        const worker = this.#worker;

        clearTimeout(this.#idle);
        this.#worker = null;
        this.#ready = null;
        worker?.process.stdin.end();
        worker?.process.kill();
    }

    #start(): Promise<void> {
        const worker: Worker = {
            process: spawn("uv", ARGS, { stdio: "pipe" }),
            waiting: new Map(),
        };
        let stderr = "";

        this.#worker = worker;
        worker.process.stderr.setEncoding("utf8").on("data", (chunk: string) => {
            stderr = (stderr + chunk).slice(-4000);
        });
        // A write to a worker that just died; its exit says why.
        worker.process.stdin.on("error", () => undefined);

        return new Promise<void>((resolve, reject) => {
            const fail = (error: Error): void => {
                if (this.#worker === worker) {
                    this.#worker = null;
                    this.#ready = null;
                }

                reject(error);

                for (const waiting of worker.waiting.values()) {
                    waiting.reject(error);
                }

                worker.waiting.clear();
            };

            worker.process.on("error", (error) => {
                fail(new Error(`Could not start uv: ${error.message}`));
            });
            worker.process.on("exit", (code) => {
                fail(new Error(`The voice model stopped (${String(code)}): ${lastLine(stderr)}`));
            });
            createInterface({ input: worker.process.stdout }).on("line", (line) => {
                let message: unknown;

                try {
                    message = JSON.parse(line);
                } catch {
                    return;
                }

                if (!isRecord(message)) {
                    return;
                }

                if (message["ready"] === true) {
                    resolve();

                    return;
                }

                const id = message["id"];
                const waiting = typeof id === "number" ? worker.waiting.get(id) : undefined;

                if (typeof id !== "number" || waiting === undefined) {
                    return;
                }

                worker.waiting.delete(id);

                const wav = message["wav"];
                const error = message["error"];

                if (typeof wav === "string") {
                    waiting.resolve(Buffer.from(wav, "base64"));
                } else {
                    waiting.reject(
                        new Error(typeof error === "string" ? error : "No audio came back."),
                    );
                }
            });
        });
    }
}
