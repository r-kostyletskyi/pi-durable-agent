import assert from "node:assert/strict";
import { describe, it } from "node:test";

import type { EntryRecord } from "@earendil-works/pi-durable";

import { projectEntry, projectLive } from "../server/projection.ts";

void describe("live generation retry", () => {
    void it("says why the model's attempt failed and when the next one is due, until it starts", () => {
        const waiting = projectLive(
            {
                generation: {
                    attempt: 2,
                    retry: { from: 1000, at: 6000, error: "429 overloaded" },
                },
            },
            undefined,
            undefined,
        );

        assert.deepEqual(waiting.retry, { at: 6000, error: "429 overloaded" });
        assert.equal(
            projectLive({ generation: { attempt: 2 } }, undefined, undefined).retry,
            undefined,
        );
    });
});

void describe("live compaction", () => {
    void it("says a compaction is running while the harness lists one, and stops when it is done", () => {
        const running = projectLive(
            {
                compactions: [
                    {
                        taskId: 3,
                        trigger: "threshold",
                        blocking: true,
                        attempt: 1,
                    },
                ],
            },
            undefined,
            undefined,
        );

        assert.equal(running.compacting, true, "the mark can spin while the summary is written");
        assert.equal(
            running.compactionRetrying,
            false,
            "a first attempt is not a retry, so the pill stays quiet",
        );
        assert.equal(projectLive({ compactions: [] }, undefined, undefined).compacting, undefined);
        assert.equal(projectLive({}, undefined, undefined).compacting, undefined);
    });

    void it("says a waiting attempt is a retry", () => {
        const live = projectLive(
            {
                compactions: [
                    {
                        taskId: 4,
                        trigger: "manual",
                        blocking: false,
                        attempt: 2,
                        retry: { at: 1, error: "429" },
                    },
                ],
            },
            undefined,
            undefined,
        );

        assert.equal(live.compacting, true);
        assert.equal(live.compactionRetrying, true);
    });

    void it("keeps the failure the harness keeps, until a compaction succeeds", () => {
        const failed = projectLive(
            {
                compactionFailure: {
                    taskId: 5,
                    trigger: "manual",
                    error: "Compaction failed: 429",
                },
            },
            undefined,
            undefined,
        );

        assert.deepEqual(failed.compactionFailed, { error: "Compaction failed: 429" });
        assert.equal(failed.compacting, undefined, "nothing is running any more");
        assert.equal(
            projectLive(
                { compactionFailure: { taskId: 5, trigger: "manual" } },
                undefined,
                undefined,
            ).compactionFailed,
            undefined,
            "no text to show, so no mark",
        );
    });
});

void describe("a streamed answer's tool calls", () => {
    const streaming = (...content: unknown[]) =>
        projectLive({ generation: { message: { content } } }, undefined, undefined).blocks;
    const call = (id: string, args: unknown) => ({
        type: "toolCall",
        id,
        name: "write",
        arguments: args,
    });

    void it("leaves out the arguments of the call still being written, which grow with every commit", () => {
        assert.deepEqual(streaming(call("a", { path: "big.txt", content: "row 1" })), [
            { type: "toolCall", id: "a", name: "write", args: {} },
        ]);
    });

    void it("carries the arguments of a call the answer has moved past", () => {
        const done = { path: "big.txt", content: "all of it" };

        assert.deepEqual(
            streaming(call("a", done), call("b", { path: "next" }), { type: "text", text: "x" }),
            [
                { type: "toolCall", id: "a", name: "write", args: done },
                { type: "toolCall", id: "b", name: "write", args: { path: "next" } },
                { type: "text", text: "x" },
            ],
        );
    });
});

void describe("queued messages", () => {
    const inbox = (items: unknown[]) => ({ items });

    void it("shows what was typed, not the skill expansion the agent reads", () => {
        const live = projectLive(
            undefined,
            undefined,
            inbox([
                {
                    id: 7,
                    mode: "steer",
                    content: [{ type: "text", text: "skill instructions\n\nfix the test" }],
                    entry: { kind: "chat.user", data: { text: "/skill:tdd fix the test" } },
                },
            ]),
        );

        assert.deepEqual(live.queued, [{ id: 7, mode: "steer", text: "/skill:tdd fix the test" }]);
    });

    void it("carries the files of a queued input, with their paths", () => {
        const live = projectLive(
            undefined,
            undefined,
            inbox([
                {
                    id: 8,
                    mode: "followUp",
                    content: [{ type: "text", text: "look at this" }],
                    entry: {
                        kind: "chat.user",
                        data: {
                            text: "look at this",
                            files: [
                                {
                                    path: "/data/uploads/1-a.png",
                                    name: "a.png",
                                    size: 12,
                                    image: true,
                                },
                            ],
                        },
                    },
                },
            ]),
        );

        assert.deepEqual(live.queued, [
            {
                id: 8,
                mode: "followUp",
                text: "look at this",
                files: [{ path: "/data/uploads/1-a.png", name: "a.png", size: 12, image: true }],
            },
        ]);
    });

    void it("falls back to the message itself when the input carries no entry", () => {
        const live = projectLive(
            undefined,
            undefined,
            inbox([{ id: 9, mode: "steer", content: [{ type: "text", text: "plain words" }] }]),
        );

        assert.deepEqual(live.queued, [{ id: 9, mode: "steer", text: "plain words" }]);
    });

    void it("says who wrote a message the person did not type", () => {
        const live = projectLive(
            undefined,
            undefined,
            inbox([
                {
                    id: 11,
                    mode: "steer",
                    content: "[agent Scout (scout) finished]\n\nfound it",
                    entry: {
                        kind: "subagents.report",
                        data: { text: "found it", author: "Scout", session: 4 },
                    },
                },
            ]),
        );

        assert.deepEqual(live.queued, [
            { id: 11, mode: "steer", text: "found it", author: { name: "Scout", session: 4 } },
        ]);
    });

    void it("lists no writes and nothing when the inbox is empty", () => {
        assert.equal(
            projectLive(undefined, undefined, inbox([{ id: 10, mode: "write", entry: {} }])).queued,
            undefined,
        );
        assert.equal(projectLive(undefined, undefined, inbox([])).queued, undefined);
    });
});

void describe("messages the person did not type", () => {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- a written entry, without the harness that brands its ids
    const entry = (value: object): EntryRecord => value as unknown as EntryRecord;
    const record = (kind: string, data: unknown): EntryRecord =>
        entry({
            id: 3,
            conversationId: 1,
            kind,
            data,
            model: [{ role: "user", content: "[agent Scout (scout) finished]\n\nfound it" }],
        });

    void it("shows an application input with an author as a message from it", () => {
        assert.deepEqual(
            projectEntry(
                record("subagents.report", { text: "found it", author: "Scout", session: 4 }),
            ),
            { id: 3, kind: "user", text: "found it", author: { name: "Scout", session: 4 } },
        );
    });

    void it("carries the model an author reported, and drops one it did not", () => {
        const author = (data: Record<string, unknown>) => {
            const projected = projectEntry(record("subagents.report", data));

            return projected.kind === "user" ? projected.author : undefined;
        };

        assert.deepEqual(author({ author: "Scout", model: "faux/profile" }), {
            name: "Scout",
            model: "faux/profile",
        });
        assert.deepEqual(author({ author: "Scout", model: "" }), { name: "Scout" });
        assert.deepEqual(author({ author: "Scout", model: 7 }), { name: "Scout" });
        assert.deepEqual(author({ author: "Scout" }), { name: "Scout" });
    });

    void it("keeps an application entry without an author out of the conversation", () => {
        assert.deepEqual(projectEntry(record("other.input", { text: "found it" })), {
            id: 3,
            kind: "other",
            entryKind: "other.input",
        });
    });
});

void describe("live tools", () => {
    void it("say that a call runs, not what it has printed so far", () => {
        const live = projectLive(
            {
                run: {},
                tools: [
                    {
                        callId: "c1",
                        name: "bash",
                        status: "running",
                        output: "line\n".repeat(2000),
                    },
                    { callId: "c2", name: "read", status: "done", output: "done" },
                ],
            },
            undefined,
            undefined,
        );

        assert.deepEqual(live.tools, [
            { callId: "c1", name: "bash", status: "running" },
            { callId: "c2", name: "read", status: "done" },
        ]);
    });
});

void describe("a tool's own calls", () => {
    // Test data: plain JSON in the shape the harness stores; ids are branded only in its types.
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion
    const entry = (value: object): EntryRecord => value as unknown as EntryRecord;
    const result = (toolName: string, details: unknown): EntryRecord =>
        entry({
            id: 9,
            conversationId: 1,
            kind: "pi.tool-result",
            model: [
                {
                    role: "toolResult",
                    toolCallId: "c1",
                    toolName,
                    content: [{ type: "text", text: "done" }],
                    isError: false,
                    details,
                },
            ],
        });
    const long = "x".repeat(300);

    void it("shows a script's calls as it ended, reading the cut preview and the subject", () => {
        const projected = projectEntry(
            result("codemode", {
                calls: [
                    {
                        id: 1,
                        name: "edit",
                        // As code mode cuts it: not JSON any more.
                        args: '{"path":"README.md","edits":[{"oldText":"  server\'s status. Turning the ext...',
                        status: "ok",
                        durationMs: 2,
                        subject: { path: "docs/README.md" },
                    },
                    {
                        id: 2,
                        name: "bash",
                        args: JSON.stringify({ command: "pnpm check", timeout: 900 }),
                        status: "error",
                        durationMs: 4000,
                        error: "exit 1",
                    },
                    { id: 3, name: "read", args: "{}", status: "lost" },
                ],
            }),
        );

        assert.ok(projected.kind === "toolResult");
        assert.deepEqual(projected.calls, [
            // The cut `oldText` is not whole, so it is not read; the subject's path wins over the argument.
            {
                name: "edit",
                args: { path: "docs/README.md" },
                status: "ok",
                durationMs: 2,
            },
            {
                name: "bash",
                args: { command: "pnpm check", timeout: 900 },
                status: "error",
                durationMs: 4000,
                error: "exit 1",
            },
        ]);
        assert.equal(
            (() => {
                const plain = projectEntry(result("read", { calls: "no" }));

                return plain.kind === "toolResult" ? plain.calls : "not a result";
            })(),
            undefined,
        );
    });

    void it("shows the calls a running tool has made so far, under that tool only", () => {
        const live = projectLive(
            {
                run: {},
                tools: [{ callId: "c1", name: "codemode", status: "running" }],
                nestedTools: [
                    {
                        parentCallId: "c1",
                        callId: "c1/c1",
                        name: "write",
                        status: "done",
                        arguments: { path: "a.ts", content: long, flags: ["x"] },
                        summary: { isError: true, durationMs: 5, error: "denied" },
                    },
                    {
                        parentCallId: "c1",
                        callId: "c1/c2",
                        name: "bash",
                        status: "running",
                        arguments: { command: "pnpm test" },
                    },
                    {
                        parentCallId: "c9",
                        callId: "c9/c1",
                        name: "read",
                        status: "running",
                        arguments: {},
                    },
                ],
            },
            undefined,
            undefined,
        );

        assert.deepEqual(live.tools?.[0]?.calls, [
            {
                name: "write",
                args: { path: "a.ts", content: `${"x".repeat(200)}…` },
                status: "error",
                durationMs: 5,
                error: "denied",
            },
            { name: "bash", args: { command: "pnpm test" }, status: "running" },
        ]);
    });
});
