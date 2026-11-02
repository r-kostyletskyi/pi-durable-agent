import assert from "node:assert/strict";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import type { PromptInput } from "@earendil-works/pi-durable";

import { ActionError, type Host } from "../../server/sdk.ts";
import { compose } from "./prompt.ts";
import { DEFAULT_GUIDANCE, localDate, parseConfig, statusOf, type PersonalConfig } from "./refs.ts";
import personal, { actions } from "./server.ts";

const TODAY = "2026-11-02";

function hostFor(dir: string, owners: ReadonlyMap<number, number> = new Map()): Host {
    return {
        name: "personal",
        cwd: ".",
        dataDir: dir,
        log: () => undefined,
        onCommit: () => undefined,
        onDispose: () => undefined,
        shapeModelRequests: () => undefined,
        registerModelProvider: () => () => undefined,
        wrapModelFetch: () => undefined,
        resolveModelAuth: () => Promise.resolve(undefined),
        contextWindow: () => undefined,
        sessionRequest: () => Promise.resolve(undefined),
        sessionTitle: () => Promise.resolve(null),
        sessionName: () => Promise.resolve(null),
        sessionOwner: (session) => Promise.resolve(owners.get(session)),
        setSessionTitle: () => Promise.resolve(),
        readDoc: (doc) => Promise.resolve(doc.definition.initial()),
        setSessionMark: () => undefined,
        notifySessionChanged: () => undefined,
        folderGroup: () => undefined,
        toolOwner: () => undefined,
        notify: () => undefined,
    };
}

/** What the section reads of a prompt build is the conversation's id and nothing else. */
function inputFor(conversation: number): PromptInput {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the section reads only `conversationId`, which the harness would brand
    return { conversationId: conversation } as PromptInput;
}

async function prompt(host: Host, conversation: number): Promise<string | undefined> {
    const sections = personal(host).sections ?? [];
    const found = sections.find((each) => each.key === "personal");

    assert.ok(found, "the extension installs a `personal` section");

    return await found.render(inputFor(conversation), BACKGROUND_CONTEXT);
}

function call(host: Host, name: "get" | "set", args?: unknown): Promise<unknown> {
    const action = actions(host)[name];

    assert.ok(action);

    return Promise.resolve(action({ args, session: null }));
}

function configWith(patch: Partial<PersonalConfig> = {}): PersonalConfig {
    return {
        instructions: "",
        pdp: { enabled: false, guidance: DEFAULT_GUIDANCE, topics: [] },
        ...patch,
    };
}

function shift(date: string, days: number): string {
    const [year = 0, month = 1, day = 1] = date.split("-").map(Number);

    return localDate(new Date(year, month - 1, day + days));
}

void describe("personal", () => {
    let dir = "";

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "personal-"));
    });

    afterEach(async () => {
        await rm(dir, { recursive: true, force: true });
    });

    void it("adds no section to a conversation that has an owner, and one to a top-level session", async () => {
        const host = hostFor(dir, new Map([[7, 3]]));

        await call(host, "set", configWith({ instructions: "Answer briefly." }));

        assert.equal(await prompt(host, 7), undefined);
        assert.match((await prompt(host, 3)) ?? "", /Answer briefly\./);
    });

    void it("sends the trimmed instructions alone when the plan is off", async () => {
        const host = hostFor(dir);

        await call(host, "set", configWith({ instructions: "\n  Speak plainly.  \n" }));

        assert.equal(await prompt(host, 1), "Speak plainly.");
    });

    void it("leaves the plan out while it is switched off, even with topics", async () => {
        const host = hostFor(dir);
        const topics = [
            { topic: "Rust ownership", deadline: shift(localDate(new Date()), 5), done: false },
        ];

        await call(
            host,
            "set",
            configWith({
                instructions: "Be direct.",
                pdp: { enabled: false, guidance: "Teach me.", topics },
            }),
        );

        const text = (await prompt(host, 1)) ?? "";

        assert.match(text, /Be direct\./);
        assert.doesNotMatch(text, /Rust ownership/);
        assert.doesNotMatch(text, /Personal development plan/);
        assert.doesNotMatch(text, /Teach me\./);
    });

    void it("sends the plan with its guidance and a status for every topic when it is on", async () => {
        const host = hostFor(dir);
        const today = localDate(new Date());

        await call(
            host,
            "set",
            configWith({
                pdp: {
                    enabled: true,
                    guidance: "Teach me.",
                    topics: [
                        { topic: "SQL indexes", deadline: shift(today, -1), done: false },
                        { topic: "TCP", deadline: shift(today, 31), done: false },
                    ],
                },
            }),
        );

        const text = (await prompt(host, 1)) ?? "";

        assert.match(
            text,
            /## Personal development plan\n\nTeach me\.\n\n\| Topic \| Deadline \| Status \|/,
        );
        assert.match(text, new RegExp(`\\| SQL indexes \\| ${shift(today, -1)} \\| overdue \\|`));
        assert.match(text, new RegExp(`\\| TCP \\| ${shift(today, 31)} \\| planned \\|`));
    });

    void it("adds no section when there are no instructions and the plan has nothing to say", async () => {
        const host = hostFor(dir);

        assert.equal(await prompt(host, 1), undefined);

        await call(
            host,
            "set",
            configWith({ instructions: "   ", pdp: { enabled: true, guidance: "x", topics: [] } }),
        );

        assert.equal(await prompt(host, 1), undefined);
    });

    void it("applies a saved change to the next prompt without a reload", async () => {
        const host = hostFor(dir);

        await call(host, "set", configWith({ instructions: "First." }));
        assert.equal(await prompt(host, 1), "First.");

        await call(host, "set", configWith({ instructions: "Second." }));
        assert.equal(await prompt(host, 1), "Second.");
    });

    void it("counts a topic down to its deadline: overdue, due soon for 30 days, then planned, and done wins", () => {
        const on = (deadline: string, done = false) => ({ topic: "t", deadline, done });

        assert.equal(statusOf(on("2026-11-01"), TODAY), "overdue");
        assert.equal(statusOf(on("2026-11-02"), TODAY), "due soon");
        assert.equal(statusOf(on("2026-12-02"), TODAY), "due soon");
        assert.equal(statusOf(on("2026-12-03"), TODAY), "planned");
        assert.equal(statusOf(on("2026-11-01", true), TODAY), "done");
        assert.equal(statusOf(on("2027-06-01", true), TODAY), "done");

        const text = compose(
            configWith({
                pdp: {
                    enabled: true,
                    guidance: "",
                    topics: [
                        { topic: "a", deadline: "2026-11-01", done: false },
                        { topic: "b", deadline: "2026-11-02", done: false },
                        { topic: "c", deadline: "2026-12-02", done: false },
                        { topic: "d", deadline: "2026-12-03", done: false },
                        { topic: "e", deadline: "2026-11-01", done: true },
                    ],
                },
            }),
            TODAY,
        );

        assert.equal(
            text,
            [
                "## Personal development plan",
                [
                    "| Topic | Deadline | Status |",
                    "| --- | --- | --- |",
                    "| a | 2026-11-01 | overdue |",
                    "| b | 2026-11-02 | due soon |",
                    "| c | 2026-12-02 | due soon |",
                    "| d | 2026-12-03 | planned |",
                    "| e | 2026-11-01 | done |",
                ].join("\n"),
            ].join("\n\n"),
        );
    });

    void it("keeps a topic with a pipe or a line break in one table cell", () => {
        const text = compose(
            configWith({
                pdp: {
                    enabled: true,
                    guidance: "",
                    topics: [{ topic: "a | b\nc", deadline: "2026-11-02", done: false }],
                },
            }),
            TODAY,
        );

        assert.match(text ?? "", /\| a \\\| b c \| 2026-11-02 \| due soon \|/);
    });

    void it("rejects a settings change with a wrong shape and leaves the file as it was", async () => {
        const host = hostFor(dir);
        const good = configWith({
            instructions: "Keep me.",
            pdp: {
                enabled: true,
                guidance: "g",
                topics: [{ topic: "ok", deadline: "2026-11-02", done: false }],
            },
        });

        await call(host, "set", good);

        const before = await readFile(join(dir, "personal.json"), "utf8");
        const topic = (patch: object) => ({
            ...good,
            pdp: {
                ...good.pdp,
                topics: [{ topic: "ok", deadline: "2026-11-02", done: false, ...patch }],
            },
        });
        const wrong: [string, unknown][] = [
            ["a date that is not a day", topic({ deadline: "2026-02-30" })],
            ["a date in another format", topic({ deadline: "02/11/2026" })],
            ["an empty topic", topic({ topic: "   " })],
            ["a done that is not a boolean", topic({ done: "yes" })],
            ["an enabled that is not a boolean", { ...good, pdp: { ...good.pdp, enabled: 1 } }],
            ["instructions that are not text", { ...good, instructions: 5 }],
            ["topics that are not a list", { ...good, pdp: { ...good.pdp, topics: {} } }],
            ["nothing", undefined],
        ];

        for (const [label, value] of wrong) {
            await assert.rejects(call(host, "set", value), ActionError, label);
            assert.equal(await readFile(join(dir, "personal.json"), "utf8"), before, label);
        }

        assert.deepEqual(await call(host, "get"), good);
    });

    void it("names the field that is wrong", async () => {
        await assert.rejects(
            call(
                hostFor(dir),
                "set",
                configWith({
                    pdp: {
                        enabled: true,
                        guidance: "",
                        topics: [{ topic: "x", deadline: "soon", done: false }],
                    },
                }),
            ),
            /pdp\.topics\[0\]\.deadline/,
        );
    });

    void it("answers with the defaults while the file is missing, broken, or the wrong shape", async () => {
        const host = hostFor(dir);
        const defaults = {
            instructions: "",
            pdp: { enabled: false, guidance: DEFAULT_GUIDANCE, topics: [] },
        };

        assert.deepEqual(await call(host, "get"), defaults);

        await writeFile(join(dir, "personal.json"), "{ not json");
        assert.deepEqual(await call(host, "get"), defaults);

        await writeFile(join(dir, "personal.json"), "[1, 2]");
        assert.deepEqual(await call(host, "get"), defaults);

        await writeFile(
            join(dir, "personal.json"),
            JSON.stringify({
                instructions: 4,
                pdp: { enabled: "yes", guidance: null, topics: "none" },
            }),
        );
        assert.deepEqual(await call(host, "get"), defaults);
        assert.equal(await prompt(host, 1), undefined);
    });

    void it("keeps the valid fields and topics of a file that is only partly wrong", async () => {
        await writeFile(
            join(dir, "personal.json"),
            JSON.stringify({
                instructions: "Mine.",
                pdp: {
                    enabled: true,
                    topics: [
                        { topic: "good", deadline: "2026-11-02", done: false },
                        { topic: "", deadline: "2026-11-02", done: false },
                        { topic: "bad date", deadline: "2026-13-01", done: false },
                    ],
                },
            }),
        );

        assert.deepEqual(await call(hostFor(dir), "get"), {
            instructions: "Mine.",
            pdp: {
                enabled: true,
                guidance: DEFAULT_GUIDANCE,
                topics: [{ topic: "good", deadline: "2026-11-02", done: false }],
            },
        });
    });

    void it("trims a topic it stores and returns what it stored", async () => {
        const stored = await call(
            hostFor(dir),
            "set",
            configWith({
                pdp: {
                    enabled: true,
                    guidance: "",
                    topics: [{ topic: "  Kafka  ", deadline: "2026-11-02", done: false }],
                },
            }),
        );

        assert.equal(parseConfig(stored).pdp.topics[0]?.topic, "Kafka");
        assert.deepEqual(JSON.parse(await readFile(join(dir, "personal.json"), "utf8")), stored);
    });
});
