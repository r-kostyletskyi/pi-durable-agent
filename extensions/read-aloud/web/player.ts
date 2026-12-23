/**
 * One player for the whole page: it outlives the conversation it was started in, so switching
 * sessions does not stop the voice. The pieces are made one after another as fast as the voice can,
 * so the next one is ready long before its turn.
 */

import { useSyncExternalStore } from "react";

import { toast } from "@/lib/toast.ts";

import { messageOf } from "../../../shared/guards.ts";
import { chunksOf } from "./chunks.ts";

const ROUTE = "/api/extensions/read-aloud/http";
const RATES = [1, 1.25, 1.5, 1.75, 2];
/** An empty WAV: played during the tap, it lets a phone's browser play the real audio when it arrives. */
const SILENCE =
    "data:audio/wav;base64,UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA=";

/** `loading` waits for the model, `waiting` for the next piece; `ended` replays from the start. */
export type Phase = "idle" | "loading" | "waiting" | "playing" | "paused" | "ended";

type State = { phase: Phase; rate: number };
type Reading = {
    chunks: string[];
    clips: Promise<string>[];
    /** The pieces whose audio has arrived. */
    ready: Set<number>;
    at: number;
    abort: AbortController;
};

let state: State = { phase: "idle", rate: 1 };
let reading: Reading | null = null;
const listeners = new Set<() => void>();
const audio = new Audio();

function set(next: Partial<State>): void {
    state = { ...state, ...next };

    for (const listener of listeners) {
        listener();
    }
}

export function usePlayer(): State {
    return useSyncExternalStore(
        (listener) => {
            listeners.add(listener);

            return () => {
                listeners.delete(listener);
            };
        },
        () => state,
    );
}

async function post(route: string, body: unknown, signal: AbortSignal): Promise<Response> {
    const response = await fetch(`${ROUTE}/${route}`, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
        signal,
    });

    if (!response.ok) {
        const payload: unknown = await response.json().catch(() => undefined);
        const failure: unknown =
            typeof payload === "object" && payload !== null
                ? Reflect.get(payload, "error")
                : undefined;

        throw new Error(
            typeof failure === "string" ? failure : `Read aloud: ${String(response.status)}`,
        );
    }

    return response;
}

/** The audio of one piece, fetched once: a replay plays it again from memory. Its arrival asks for the next. */
function clip(current: Reading, at: number): Promise<string> {
    const known = current.clips[at];

    if (known !== undefined) {
        return known;
    }

    const made = post("speak", { text: current.chunks[at] }, current.abort.signal)
        .then(async (response) => response.blob())
        .then((blob) => {
            current.ready.add(at);

            if (reading === current && at + 1 < current.chunks.length) {
                // A failure is said when that piece's turn comes.
                clip(current, at + 1).catch(() => undefined);
            }

            return URL.createObjectURL(blob);
        });

    current.clips[at] = made;

    return made;
}

function fail(current: Reading, failure: unknown): void {
    if (reading === current) {
        toast.error(messageOf(failure));
        close();
    }
}

async function playAt(current: Reading, at: number): Promise<void> {
    current.at = at;

    if (!current.ready.has(at)) {
        set({ phase: "waiting" });
    }

    const url = await clip(current, at);

    if (reading !== current) {
        return;
    }

    audio.src = url;
    // A new source resets the rate to the default one.
    audio.defaultPlaybackRate = state.rate;
    audio.playbackRate = state.rate;
    await audio.play();
    set({ phase: "playing" });
}

audio.addEventListener("ended", () => {
    const current = reading;

    if (current === null || audio.src === SILENCE) {
        return;
    }

    if (current.at + 1 < current.chunks.length) {
        playAt(current, current.at + 1).catch((failure: unknown) => {
            fail(current, failure);
        });
    } else {
        set({ phase: "ended" });
    }
});

/** Reads the text from the start, in place of whatever was being read. Call it during the tap. */
export function read(text: string): void {
    close();

    const chunks = chunksOf(text);

    if (chunks.length === 0) {
        return;
    }

    const current: Reading = {
        chunks,
        clips: [],
        ready: new Set(),
        at: 0,
        abort: new AbortController(),
    };

    reading = current;
    audio.src = SILENCE;
    audio.play().catch(() => undefined);
    set({ phase: "loading" });
    post("warm", {}, current.abort.signal)
        .then(async () => (reading === current ? playAt(current, 0) : undefined))
        .catch((failure: unknown) => {
            fail(current, failure);
        });
}

/** Pause and play; after the end it starts again from the first piece. */
export function toggle(): void {
    const current = reading;

    if (current === null) {
        return;
    }

    if (state.phase === "playing") {
        audio.pause();
        set({ phase: "paused" });
    } else if (state.phase === "paused") {
        audio.play().then(
            () => set({ phase: "playing" }),
            (failure: unknown) => fail(current, failure),
        );
    } else if (state.phase === "ended") {
        playAt(current, 0).catch((failure: unknown) => {
            fail(current, failure);
        });
    }
}

/** The next speed, back to 1× after the fastest. */
export function faster(): void {
    const rate = RATES[(RATES.indexOf(state.rate) + 1) % RATES.length] ?? 1;

    audio.defaultPlaybackRate = rate;
    audio.playbackRate = rate;
    set({ rate });
}

export function close(): void {
    const current = reading;

    reading = null;
    audio.pause();
    audio.removeAttribute("src");

    if (current !== null) {
        current.abort.abort();

        for (const made of current.clips) {
            made.then(
                (url) => URL.revokeObjectURL(url),
                () => undefined,
            );
        }
    }

    set({ phase: "idle" });
}
