/**
 * What a phone watching a working session is sent. A real server runs in a temporary folder with a faux model that
 * streams a long answer, and two clients read its event stream as raw HTTP: one from before the run, one that joins
 * halfway. The frames are counted, their bytes are summed, and each client's screen is rebuilt by `withEvent`.
 */

import assert from "node:assert/strict";
import { get as httpGet } from "node:http";
import { join } from "node:path";
import { after, before, describe, it } from "node:test";
import { setTimeout as delay } from "node:timers/promises";

import type { ClientBlock, ServerEvent } from "../shared/protocol.ts";
import { START, withEvent } from "../web/src/lib/conversation-state.ts";
import { WRITE_ANSWER, WRITE_CONTENT, WRITE_PATH } from "./fixtures/faux-big-write-model.ts";
import { STATUS_TEXT, STATUS_TITLE } from "./fixtures/faux-status-extension.ts";
import { ANSWER, THINKING } from "./fixtures/faux-streaming-model.ts";
import { cleanUp, linkExtension, REPO, sandbox, startServer } from "./fixtures/server.ts";

/** `LIVE_FRAME_MS` in `server/streams/conversation.ts`. */
const WINDOW_MS = 250;

/**
 * A real server in a temporary folder, with one faux model from `test/fixtures`, and nothing else unless `others`
 * names more fixtures to install as extensions, by the folder each is installed under.
 */
async function sandboxServer(
    fixture = "faux-streaming-model.ts",
    others: Record<string, string> = {},
): Promise<{ base: string; cwd: string }> {
    const box = await sandbox("live-frames");

    await linkExtension(box, "fauxmodel", { "server.ts": join(REPO, "test", "fixtures", fixture) });

    for (const [folder, other] of Object.entries(others)) {
        await linkExtension(box, folder, { "server.ts": join(REPO, "test", "fixtures", other) });
    }

    const { base, cwd } = await startServer({ box, env: { MODEL: "fx/m1" } });

    return { base, cwd };
}

async function post(base: string, path: string, body: unknown): Promise<unknown> {
    const response = await fetch(base + path, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
    });

    assert.equal(response.ok, true, `${path}: ${String(response.status)}`);

    return await response.json();
}

function eventOf(frame: string): ServerEvent {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the server wrote this JSON
    return JSON.parse(frame) as ServerEvent;
}

type Frame = { at: number; bytes: number; event: ServerEvent };

type Watch = { frames: Frame[]; stop: () => void };

/** One conversation stream read as plain bytes, so a frame's size is what the phone is sent. */
function watch(base: string, session: number): Watch {
    const started = performance.now();
    const frames: Frame[] = [];
    const request = httpGet(`${base}/api/events?session=${String(session)}`);
    let buffered = "";

    request.on("response", (response) => {
        response.setEncoding("utf8");
        response.on("data", (chunk: string) => {
            const parts = (buffered + chunk).split("\n\n");

            buffered = parts.pop() ?? "";

            for (const part of parts) {
                if (part.startsWith("data: ")) {
                    const data = part.slice(6);

                    frames.push({
                        at: performance.now() - started,
                        bytes: Buffer.byteLength(data),
                        event: eventOf(data),
                    });
                }
            }
        });
    });
    request.on("error", () => undefined);

    return {
        frames,
        stop: () => {
            request.destroy();
        },
    };
}

async function until(what: string, ready: () => boolean, within: number): Promise<void> {
    for (const end = performance.now() + within; performance.now() < end;) {
        if (ready()) {
            return;
        }

        await delay(20);
    }

    assert.fail(`${what} did not happen within ${String(within)} ms`);
}

const textOf = (blocks: readonly ClientBlock[] | undefined, type: "text" | "thinking"): string =>
    blocks?.flatMap((block) => (block.type === type ? [block.text] : [])).join("") ?? "";

const liveOf = (frames: readonly Frame[]) =>
    frames.flatMap(({ event }) => (event.type === "live" ? [event.live] : []));

/** The run is over for a stream once a frame says the agent stopped, after one said it worked. */
const ended = (frames: readonly Frame[]): boolean => {
    const lives = liveOf(frames);
    const started = lives.findIndex((live) => live.busy);

    return started !== -1 && lives.slice(started).some((live) => !live.busy);
};

/** Every state a screen passes through, with `withEvent`, and the last one. */
function replay(frames: readonly Frame[]) {
    let state = START;
    const screens: (typeof START)[] = [];

    for (const { event } of frames) {
        state = withEvent(state, event);
        screens.push(state);
    }

    return { screens, state };
}

type Run = { early: Watch; joined: Watch; joinedAfter: number };

let run: Run;

before(async () => {
    const { base, cwd } = await sandboxServer();
    const created = await post(base, "/api/sessions", { cwd });

    assert.ok(typeof created === "object" && created !== null, "a session was created");

    const session = Number(Reflect.get(created, "session"));
    const early = watch(base, session);

    await until("the hello", () => early.frames.length > 0, 5000);
    await post(base, "/api/messages", { session, text: "go" });

    // The second client comes when the answer has grown a while: what it is sent must carry on from its hello.
    await until(
        "a dozen live frames",
        () => early.frames.filter(({ event }) => event.type === "live").length >= 12,
        20_000,
    );

    const joined = watch(base, session);
    const joinedAfter = early.frames.length;

    await until("the run to end", () => ended(early.frames) && ended(joined.frames), 20_000);
    early.stop();
    joined.stop();
    run = { early, joined, joinedAfter };
});

after(cleanUp);

void describe("the live frames of a working session", () => {
    void it("come once per window, and the last one says the agent stopped", () => {
        const { frames } = run.early;
        const lives = frames.filter(({ event }) => event.type === "live");
        const entries = frames.filter(({ event }) => event.type === "entries").length;
        const first = lives[0];
        const last = lives.at(-1);

        assert.ok(first !== undefined && last?.event.type === "live");
        assert.equal(last.event.live.busy, false, "the end of the run is not swallowed");

        const span = last.at - first.at;
        // One for the first token and one for each entry that comes with its own, which cannot wait.
        const allowed = Math.floor(span / WINDOW_MS) + 1 + entries + 1;

        assert.ok(
            lives.length <= allowed,
            `${String(lives.length)} live frames in ${span.toFixed(0)} ms, at most ${String(allowed)} expected`,
        );
    });

    void it("rebuild the answer a client holds, never wrong and never short", () => {
        const { screens, state } = replay(run.early.frames);
        let longest = 0;

        for (const { live } of screens) {
            const answer = textOf(live.blocks, "text");
            const thinking = textOf(live.blocks, "thinking");

            assert.ok(ANSWER.startsWith(answer), "the streamed answer is a start of the real one");
            assert.ok(
                THINKING.startsWith(thinking),
                "the streamed thinking is a start of the real one",
            );
            longest = Math.max(longest, answer.length);
        }

        const committed = state.entries.findLast((entry) => entry.kind === "assistant");

        assert.equal(textOf(committed?.blocks, "text"), ANSWER, "the committed answer is whole");
        assert.ok(
            longest > ANSWER.length / 2,
            `the streamed answer reached ${String(longest)} characters`,
        );
        assert.equal(
            state.live.blocks,
            undefined,
            "the run's last frame leaves no streamed answer",
        );
    });

    void it("rebuild it for a client that joined halfway too", () => {
        const { screens } = replay(run.joined.frames);
        const hello = screens[0];
        const early = replay(run.early.frames).screens.map(({ live }) =>
            textOf(live.blocks, "text"),
        );

        assert.ok(
            textOf(hello?.live.blocks, "text").length > 0,
            "the hello carried a part of the answer",
        );

        for (const { live } of screens) {
            assert.ok(ANSWER.startsWith(textOf(live.blocks, "text")), "a start of the real answer");
        }

        const held = textOf(hello?.live.blocks, "text").length;
        const afterHello = run.joined.frames
            .slice(1)
            .reduce((sum, { event, bytes }) => (event.type === "live" ? sum + bytes : sum), 0);
        // What came after the hello is the rest of the answer and the framing of each frame, not the answer again.
        const bound = ANSWER.length - held + 8000;

        assert.ok(
            afterHello < bound,
            `${String(afterHello)} bytes after the hello, under ${String(bound)} expected`,
        );

        const lastWith = (texts: string[]): string =>
            texts.filter((text) => text !== "").at(-1) ?? "";
        const joined = screens.map(({ live }) => textOf(live.blocks, "text"));

        assert.equal(
            lastWith(joined),
            lastWith(early),
            "both clients end with the same streamed answer",
        );
    });

    void it("grow with what is new, not with what was already sent", () => {
        const sent = run.early.frames.reduce(
            (sum, { event, bytes }) => (event.type === "live" ? sum + bytes : sum),
            0,
        );

        // Measured: the answer and its thinking once plus JSON framing is about 1.06 times their length; a whole
        // block in every frame was 8.5 times (one frame per commit, 20 times).
        const bound = 2 * (ANSWER.length + THINKING.length);

        assert.ok(
            sent < bound,
            `${String(sent)} bytes of live frames, under ${String(bound)} expected`,
        );
    });
});

void describe("the live frames of a long write call", () => {
    let frames: Frame[];

    before(async () => {
        const { base, cwd } = await sandboxServer("faux-big-write-model.ts");
        const created = await post(base, "/api/sessions", { cwd });

        assert.ok(typeof created === "object" && created !== null, "a session was created");

        const session = Number(Reflect.get(created, "session"));
        const stream = watch(base, session);

        await until("the hello", () => stream.frames.length > 0, 5000);
        await post(base, "/api/messages", { session, text: "go" });
        await until("the run to end", () => ended(stream.frames), 30_000);
        stream.stop();
        frames = stream.frames;
    });

    const callsOf = (blocks: readonly ClientBlock[] | undefined) =>
        blocks?.flatMap((block) => (block.type === "toolCall" ? [block] : [])) ?? [];

    void it("send the call's arguments once, not in every frame that carries the call", () => {
        const withCall = liveOf(frames).filter(({ blocks }) => callsOf(blocks).length > 0);
        const sent = frames.reduce(
            (sum, { event, bytes }) => (event.type === "live" ? sum + bytes : sum),
            0,
        );
        // The file once, the answer once, and framing; the call repeated in each of these frames was three times that.
        const bound = 2 * (WRITE_CONTENT.length + WRITE_ANSWER.length);

        assert.ok(
            withCall.length >= 10,
            `${String(withCall.length)} frames carried the call, enough for a repeat to show`,
        );
        assert.ok(
            sent < bound,
            `${String(sent)} bytes of live frames, under ${String(bound)} expected`,
        );
    });

    void it("leave the screen holding the arguments the entry commits", () => {
        let state = START;
        const seen: unknown[] = [];

        for (const { event } of frames) {
            state = withEvent(state, event);

            for (const call of callsOf(state.live.blocks)) {
                assert.ok(call.args !== undefined, "no screen holds a call without its arguments");
                seen.push(call.args);
            }
        }

        const committed = state.entries
            .flatMap((entry) => (entry.kind === "assistant" ? entry.blocks : []))
            .flatMap((block) => (block.type === "toolCall" ? [block] : []));
        const expected = { path: WRITE_PATH, content: WRITE_CONTENT };
        const complete = seen.findIndex(
            (args) => JSON.stringify(args) === JSON.stringify(expected),
        );

        assert.equal(committed.length, 1);
        assert.deepEqual(committed[0]?.args, expected);
        assert.notEqual(complete, -1, "a screen held the call as the entry has it");
        assert.deepEqual(
            seen.slice(complete),
            seen.slice(complete).map(() => expected),
            "every screen after that kept the same arguments",
        );
    });
});

void describe("the live frames of a session with a message waiting", () => {
    const WAITING = "please also check the tests. ".repeat(70);
    let frames: Frame[];

    before(async () => {
        const { base, cwd } = await sandboxServer();
        const created = await post(base, "/api/sessions", { cwd });

        assert.ok(typeof created === "object" && created !== null, "a session was created");

        const session = Number(Reflect.get(created, "session"));
        const stream = watch(base, session);

        await until("the hello", () => stream.frames.length > 0, 5000);
        await post(base, "/api/messages", { session, text: "go" });
        await until(
            "a few live frames",
            () => stream.frames.filter(({ event }) => event.type === "live").length >= 2,
            20_000,
        );
        // A follow-up waits for the end of the run, so it is queued through the whole streamed answer.
        await post(base, "/api/messages", { session, text: WAITING, mode: "followUp" });
        await until(
            "the message to be taken and the run to end",
            () =>
                liveOf(stream.frames).some(({ queued }) => queued !== undefined) &&
                liveOf(stream.frames).at(-1)?.busy === false,
            30_000,
        );
        stream.stop();
        frames = stream.frames;
    });

    const queuedFrames = () =>
        liveOf(frames).filter(({ queued }) => queued !== undefined && queued.length > 0);

    void it("send a waiting message once, not in every frame while the answer streams", () => {
        assert.equal(queuedFrames().length, 1, "the message went out in one frame");
    });

    void it("leave the screen showing it while it waits, and clear it when it is taken", () => {
        let state = START;
        const shown: number[] = [];

        for (const { event } of frames) {
            state = withEvent(state, event);

            if (event.type === "live") {
                shown.push(state.live.queued?.length ?? 0);
            }
        }

        const first = shown.findIndex((count) => count === 1);
        const cleared = shown.findIndex((count, at) => at > first && count === 0);

        assert.notEqual(first, -1, "the message appeared");
        assert.notEqual(cleared, -1, "the message was cleared when it left the queue");
        assert.deepEqual(
            shown.slice(first, cleared),
            shown.slice(first, cleared).map(() => 1),
            "every frame in between still showed it",
        );
    });
});

void describe("a stop or an interrupt with a message waiting", () => {
    const ends = [
        { name: "a stop", path: "/api/abort", body: {} },
        {
            name: "an interrupt",
            path: "/api/messages",
            body: { text: "instead", mode: "interrupt" },
        },
    ];

    for (const end of ends) {
        void it(`answers the waiting message on ${end.name}, so the screen can put it back in the composer`, async () => {
            const { base, cwd } = await sandboxServer();
            const created = await post(base, "/api/sessions", { cwd });

            assert.ok(typeof created === "object" && created !== null, "a session was created");

            const session = Number(Reflect.get(created, "session"));
            const stream = watch(base, session);

            await until("the hello", () => stream.frames.length > 0, 5000);
            await post(base, "/api/messages", { session, text: "go" });
            await post(base, "/api/messages", { session, text: "and the tests", mode: "followUp" });
            await until(
                "the message to wait",
                () => liveOf(stream.frames).some(({ queued }) => queued !== undefined),
                20_000,
            );

            const answered = await post(base, end.path, { session, ...end.body });

            stream.stop();
            const withdrawn: unknown = Reflect.get(Object(answered), "withdrawn");

            assert.ok(Array.isArray(withdrawn));
            assert.deepEqual(
                withdrawn.map((item: unknown) => [
                    Reflect.get(Object(item), "mode"),
                    Reflect.get(Object(item), "text"),
                ]),
                [["followUp", "and the tests"]],
            );
        });
    }
});

void describe("the live frames of a session with an extension status", () => {
    let frames: Frame[];

    before(async () => {
        const { base, cwd } = await sandboxServer("faux-streaming-model.ts", {
            "faux-status": "faux-status-extension.ts",
        });
        const created = await post(base, "/api/sessions", { cwd });

        assert.ok(typeof created === "object" && created !== null, "a session was created");

        const session = Number(Reflect.get(created, "session"));
        const stream = watch(base, session);

        await until("the hello", () => stream.frames.length > 0, 5000);
        await post(base, "/api/messages", { session, text: "go" });
        await until("the run to end", () => ended(stream.frames), 30_000);
        stream.stop();
        frames = stream.frames;
    });

    const statusFrames = () => liveOf(frames).filter(({ status }) => status !== undefined);

    void it("send a status field once, not in every frame while the answer streams", () => {
        const field = Buffer.byteLength(
            JSON.stringify({
                source: "faux-status",
                slot: "composer",
                label: "cache",
                text: STATUS_TEXT,
                title: STATUS_TITLE,
            }),
        );
        const sent = statusFrames().reduce(
            (sum, { status }) => sum + Buffer.byteLength(JSON.stringify(status)),
            0,
        );

        assert.ok(
            liveOf(frames).length >= 10,
            `${String(liveOf(frames).length)} live frames, enough for a repeat to show`,
        );
        assert.equal(statusFrames().length, 1, "the field went out in one frame");
        assert.ok(sent < 2 * field, `${String(sent)} bytes of status, under ${String(2 * field)}`);
    });

    void it("leave the screen showing it from the frame that carried it to the end", () => {
        let state = START;
        const shown: number[] = [];

        for (const { event } of frames) {
            state = withEvent(state, event);

            if (event.type === "live") {
                shown.push(state.live.status?.length ?? 0);
            }
        }

        const first = shown.findIndex((count) => count === 1);

        assert.notEqual(first, -1, "the field appeared");
        assert.deepEqual(
            shown.slice(first),
            shown.slice(first).map(() => 1),
            "every frame after that still showed it",
        );
        assert.equal(state.live.status?.[0]?.source, "faux-status");
    });
});
