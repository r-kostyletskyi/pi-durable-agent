import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, rm, stat, symlink, writeFile } from "node:fs/promises";
import { type Server, createServer, request } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import type { PromptInput } from "@earendil-works/pi-durable";

import { ActionError, type Host } from "../../server/sdk.ts";
import * as refs from "./refs.ts";
import learning, { actions, http } from "./server.ts";

const WORK = 1;
const LESSON = 2;
const AGENT = 3;

function hostFor(dir: string, owners: ReadonlyMap<number, number> = new Map()): Host {
    return {
        name: "learning",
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
        sessionTitle: (session) => Promise.resolve(session === WORK ? "Fix the cache" : null),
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

void describe("learning", () => {
    let root = "";
    let data = "";
    let outside = "";
    let before: string | undefined;
    const owners = new Map([[AGENT, WORK]]);
    const notified: number[] = [];

    function host(): Host {
        return { ...hostFor(data, owners), notifySessionChanged: (id) => void notified.push(id) };
    }

    const action = (name: string, args: unknown, id: number, cwd: string | null) => {
        const run = actions(host())[name];

        assert.ok(run);

        return Promise.resolve(run({ args, session: { id, cwd } }));
    };
    const suggest = (args: unknown) => action("suggestions", args, WORK, "/work");
    const workspace = (slug: string) => join(root, slug);

    /** The tool reads only the conversation id and the agent's folder. */
    async function callTool(id: number, cwd: string, args: object) {
        const tool = learning(host()).tools?.find((each) => each.name === "suggest_lesson");

        assert.ok(tool, "the extension installs suggest_lesson");

        /* oxlint-disable typescript/no-unsafe-type-assertion -- the tool reads only `conversationId` and `agent()` */
        const api = { conversationId: id, agent: () => Promise.resolve({ cwd }) } as never;
        /* oxlint-enable typescript/no-unsafe-type-assertion */

        const result = await tool.execute(args, api, BACKGROUND_CONTEXT);

        return { isError: result.isError === true, text: JSON.stringify(result.output) };
    }

    async function prompt(id: number, cwd: string): Promise<string | undefined> {
        const found = learning(host()).sections?.find((each) => each.key === "learning");

        assert.ok(found, "the extension installs a `learning` section");

        /* oxlint-disable typescript/no-unsafe-type-assertion -- the section reads `conversationId` and `agent.cwd` only */
        const input = { conversationId: id, agent: { cwd } } as unknown as PromptInput;
        /* oxlint-enable typescript/no-unsafe-type-assertion */

        return await found.render(input, BACKGROUND_CONTEXT);
    }

    beforeEach(async () => {
        root = await mkdtemp(join(tmpdir(), "learning-root-"));
        data = await mkdtemp(join(tmpdir(), "learning-data-"));
        outside = await mkdtemp(join(tmpdir(), "learning-outside-"));
        before = process.env["PI_LEARNING_ROOT"];
        process.env["PI_LEARNING_ROOT"] = root;
        notified.length = 0;
    });

    afterEach(async () => {
        if (before === undefined) {
            delete process.env["PI_LEARNING_ROOT"];
        } else {
            process.env["PI_LEARNING_ROOT"] = before;
        }

        await Promise.all(
            [root, data, outside].map((dir) => rm(dir, { recursive: true, force: true })),
        );
    });

    void describe("suggest_lesson", () => {
        void it("shows a card, once per slug and subtopic", async () => {
            const first = await callTool(WORK, "/work", {
                slug: "rust",
                topic: "Rust",
                subtopic: 'Borrow "checker"',
            });

            assert.equal(first.isError, false);
            assert.match(first.text, /Lesson card shown to the user\./);

            const again = await callTool(WORK, "/work", {
                slug: "rust",
                topic: "Rust",
                subtopic: "borrow 'checker'",
            });

            assert.equal(again.isError, false);

            await callTool(WORK, "/work", { slug: "rust", topic: "Rust", subtopic: "Lifetimes" });
            await callTool(WORK, "/work", { slug: "go", topic: "Go", subtopic: "Lifetimes" });

            const { suggestions } = refs.suggestions.parse(await suggest(undefined));

            assert.deepEqual(
                suggestions.map((card) => `${card.slug}:${card.subtopic}`),
                ["rust:Borrow 'checker'", "rust:Lifetimes", "go:Lifetimes"],
            );
            assert.ok(suggestions.every((card) => card.id !== ""));
            assert.ok(notified.includes(WORK));
        });

        void it("keeps the cards in learning.json, per session", async () => {
            await callTool(WORK, "/work", { slug: "rust", topic: "Rust", subtopic: "Traits" });

            const stored: unknown = JSON.parse(await readFile(join(data, "learning.json"), "utf8"));

            assert.ok(typeof stored === "object" && stored !== null);
            assert.deepEqual(Object.keys(stored), ["suggestions"]);

            const kept: unknown = Reflect.get(stored, "suggestions");

            assert.ok(typeof kept === "object" && kept !== null);
            assert.deepEqual(Object.keys(kept), [String(WORK)]);
            assert.deepEqual(await action("suggestions", undefined, 99, "/work"), {
                suggestions: [],
            });
        });

        void it("refuses a bad slug and an empty subtopic", async () => {
            for (const slug of ["Rust", "a b", "-x", "x-", "a--b", "../x", ""]) {
                const result = await callTool(WORK, "/work", { slug, topic: "T", subtopic: "S" });

                assert.equal(result.isError, true, slug);
            }

            assert.equal(
                (await callTool(WORK, "/work", { slug: "x", topic: "T", subtopic: " " })).isError,
                true,
            );
            assert.deepEqual(await suggest(undefined), { suggestions: [] });
        });

        void it("is refused in a subagent and in a lesson session", async () => {
            const agent = await callTool(AGENT, "/work", {
                slug: "rust",
                topic: "R",
                subtopic: "S",
            });
            const lesson = await callTool(LESSON, join(workspace("rust"), "lessons"), {
                slug: "rust",
                topic: "R",
                subtopic: "S",
            });

            assert.equal(agent.isError, true);
            assert.match(agent.text, /subagent/);
            assert.equal(lesson.isError, true);
            assert.match(lesson.text, /lesson session/);
            assert.deepEqual(await action("suggestions", undefined, AGENT, "/work"), {
                suggestions: [],
            });
            assert.deepEqual(await action("suggestions", undefined, LESSON, "/work"), {
                suggestions: [],
            });
        });
    });

    void describe("actions", () => {
        async function cards(): Promise<{ id: string; slug: string }[]> {
            return refs.suggestions.parse(await suggest(undefined)).suggestions;
        }

        void it("skip removes the card and leaves the others", async () => {
            await callTool(WORK, "/work", { slug: "rust", topic: "Rust", subtopic: "Traits" });
            await callTool(WORK, "/work", { slug: "rust", topic: "Rust", subtopic: "Macros" });

            const [first, second] = await cards();

            assert.ok(first && second);
            assert.deepEqual(await action("skip", { id: first.id }, WORK, "/work"), { ok: true });
            assert.deepEqual(
                (await cards()).map((card) => card.id),
                [second.id],
            );
            await assert.rejects(action("skip", {}, WORK, "/work"), ActionError);
        });

        void it("start creates the workspace, removes the card and returns the first message", async () => {
            await callTool(WORK, "/work", { slug: "rust", topic: "Rust", subtopic: "Traits" });

            const [card] = await cards();

            assert.ok(card);

            const started = refs.start.parse(await action("start", { id: card.id }, WORK, "/work"));

            assert.equal(started.cwd, workspace("rust"));
            assert.ok((await stat(started.cwd)).isDirectory());
            assert.match(started.prompt, /^\/skill:teach\n/);
            assert.match(started.prompt, /ONE lesson on "Traits" \(topic "Rust"\)/);
            assert.match(started.prompt, /Fix the cache/);
            assert.match(started.prompt, /quiz contract/);
            assert.deepEqual(await cards(), []);
            await assert.rejects(action("start", { id: card.id }, WORK, "/work"), ActionError);
        });

        void it("start rejects an unknown id, a missing id and a bad stored slug", async () => {
            await assert.rejects(action("start", { id: "nope" }, WORK, "/work"), ActionError);
            await assert.rejects(action("start", undefined, WORK, "/work"), ActionError);

            const start = actions(host())["start"];

            assert.ok(start);
            await assert.rejects(
                Promise.resolve().then(() => start({ args: { id: "x" }, session: null })),
                ActionError,
            );

            await writeFile(
                join(data, "learning.json"),
                JSON.stringify({
                    suggestions: {
                        [String(WORK)]: [
                            { id: "bad", slug: "../escape", topic: "T", subtopic: "S" },
                        ],
                    },
                }),
            );

            await assert.rejects(action("start", { id: "bad" }, WORK, "/work"), ActionError);
            await assert.rejects(stat(join(root, "..", "escape")));
        });

        void it("lessons lists the workspace's html with titles, sorted by file", async () => {
            const lessons = join(workspace("rust"), "lessons");

            await mkdir(lessons, { recursive: true });
            await writeFile(
                join(lessons, "0002-traits.html"),
                "<title>\n  Traits &amp; bounds </title><p>x",
            );
            await writeFile(join(lessons, "0001-borrowing.html"), "<html><title>Borrowing</title>");
            await writeFile(join(lessons, "0003-plain.html"), "<p>no title</p>");
            await writeFile(join(lessons, "notes.md"), "# not a lesson");

            assert.deepEqual(
                await action("lessons", undefined, LESSON, join(workspace("rust"), "src")),
                {
                    slug: "rust",
                    lessons: [
                        { file: "0001-borrowing.html", title: "Borrowing" },
                        { file: "0002-traits.html", title: "Traits & bounds" },
                        { file: "0003-plain.html", title: "0003-plain" },
                    ],
                },
            );
        });

        void it("lessons has no slug outside the root, and none for a workspace without lessons", async () => {
            assert.deepEqual(await action("lessons", undefined, WORK, "/work"), {
                slug: null,
                lessons: [],
            });
            assert.deepEqual(await action("lessons", undefined, WORK, root), {
                slug: null,
                lessons: [],
            });
            assert.deepEqual(await action("lessons", undefined, LESSON, workspace("go")), {
                slug: "go",
                lessons: [],
            });
        });
    });

    void describe("prompt", () => {
        void it("lists workspaces and what is already learned in a work session", async () => {
            const ws = workspace("rust");

            await mkdir(join(ws, "learning-records"), { recursive: true });
            await writeFile(join(ws, "MISSION.md"), "Intro\n\n# Ship a Rust CLI\n\nwhy");
            await writeFile(
                join(ws, "learning-records", "0001-ownership.md"),
                "# Ownership moves values\n\nbody",
            );
            await writeFile(join(ws, "learning-records", "0002-no-heading.md"), "just text");
            await mkdir(workspace("go"), { recursive: true });
            await mkdir(join(root, "Not_A_Slug"), { recursive: true });

            const text = await prompt(WORK, "/work");

            assert.ok(text);
            assert.match(text, /- rust: Ship a Rust CLI/);
            assert.match(text, /already learned:\n {4}- Ownership moves values\n {4}- no-heading/);
            assert.match(text, /- go: no mission yet\n {2}- already learned: nothing yet/);
            assert.doesNotMatch(text, /Not_A_Slug/);
            assert.match(text, /suggest_lesson/);
            assert.match(text, /Never teach a full lesson/);
            assert.ok(text.includes(root));
        });

        void it("says there are no workspaces yet", async () => {
            assert.match((await prompt(WORK, "/work")) ?? "", /- none yet/);
        });

        void it("gives a lesson session the quiz contract and not the work text", async () => {
            const text = await prompt(LESSON, join(workspace("rust"), "lessons"));

            assert.ok(text);
            assert.match(text, /\/api\/extensions\/learning\/http\/quiz\.js/);
            assert.match(text, /data-quiz-submit/);
            assert.match(text, /Quiz answers for/);
            assert.match(
                text,
                /Write learning records only from graded quiz answers the user submitted/,
            );
            assert.doesNotMatch(text, /Workspaces:/);
        });

        void it("renders nothing for a subagent", async () => {
            assert.equal(await prompt(AGENT, "/work"), undefined);
            assert.equal(await prompt(AGENT, workspace("rust")), undefined);
        });
    });

    void describe("http", () => {
        let server: Server;
        let port = 0;

        beforeEach(async () => {
            const handler = http();

            server = createServer((incoming, outgoing) => {
                void Promise.resolve(
                    handler({ request: incoming, response: outgoing, path: incoming.url ?? "/" }),
                ).catch(() => {
                    outgoing.statusCode = 500;
                    outgoing.end();
                });
            });
            await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
            const address = server.address();

            assert.ok(typeof address === "object" && address !== null);
            port = address.port;

            const ws = workspace("rust");

            await mkdir(join(ws, "lessons"), { recursive: true });
            await mkdir(join(ws, "assets"), { recursive: true });
            await writeFile(join(ws, "lessons", "0001-a.html"), "<title>A</title>");
            await writeFile(join(ws, "assets", "lesson.css"), "body{}");
            await writeFile(join(ws, "assets", "pic.png"), "png");
            await writeFile(join(ws, "assets", "data.json"), "{}");
            await writeFile(join(ws, "MISSION.md"), "# secret");
            await writeFile(join(outside, "secret.html"), "<p>secret</p>");
            await writeFile(join(root, "top.html"), "<p>top</p>");
            await writeFile(join(ws, "assets", "app.js"), 'const s = "</script>";');
            await writeFile(join(root, "x.css"), "leak{}");
            await writeFile(join(outside, "secret.png"), "secret");
            await writeFile(
                join(ws, "lessons", "0002-inline.html"),
                [
                    "<title>Inline</title>",
                    '<link rel="stylesheet" href="../assets/lesson.css">',
                    '<link rel="stylesheet" href="../../x.css">',
                    '<link rel="stylesheet" href="https://example.com/a.css">',
                    '<script src="/api/extensions/learning/http/quiz.js"></script>',
                    '<script type="module" src="../assets/app.js"></script>',
                    '<script src="../assets/missing.js"></script>',
                    '<img src="../assets/pic.png" alt="pic">',
                    '<img src="../assets/out/secret.png">',
                    '<img src="../../x.png">',
                    '<img src="https://example.com/a.png">',
                ].join("\n"),
            );
            await symlink(join(outside, "secret.html"), join(ws, "lessons", "leak.html"));
            await symlink(outside, join(ws, "assets", "out"));
        });

        afterEach(async () => {
            await new Promise<void>((done) => server.close(() => done()));
        });

        /** Raw path, so that `..` and `%2e%2e` reach the handler as written. */
        function get(path: string, method = "GET") {
            return new Promise<{ status: number; headers: Record<string, unknown>; body: string }>(
                (done, fail) => {
                    const outgoing = request(
                        { host: "127.0.0.1", port, path, method },
                        (incoming) => {
                            const parts: Buffer[] = [];

                            incoming.on("data", (part: Buffer) => parts.push(part));
                            incoming.on("end", () =>
                                done({
                                    status: incoming.statusCode ?? 0,
                                    headers: incoming.headers,
                                    body: Buffer.concat(parts).toString(),
                                }),
                            );
                        },
                    );

                    outgoing.on("error", fail);
                    outgoing.end();
                },
            );
        }

        void it("serves quiz.js as script, uncached", async () => {
            const answer = await get("/quiz.js?v=1");

            assert.equal(answer.status, 200);
            assert.equal(answer.headers["content-type"], "text/javascript; charset=utf-8");
            assert.equal(answer.headers["cache-control"], "no-store");
            assert.equal(
                answer.body,
                await readFile(new URL("./quiz.js", import.meta.url), "utf8"),
            );
            assert.match(answer.body, /learning\.quiz/);
        });

        void it("serves workspace files with their type", async () => {
            const cases: [string, string][] = [
                ["/lesson/rust/lessons/0001-a.html", "text/html; charset=utf-8"],
                ["/lesson/rust/assets/lesson.css", "text/css; charset=utf-8"],
                ["/lesson/rust/assets/pic.png", "image/png"],
                ["/lesson/rust/assets/data.json", "application/json; charset=utf-8"],
            ];

            for (const [path, type] of cases) {
                const answer = await get(path);

                assert.equal(answer.status, 200, path);
                assert.equal(answer.headers["content-type"], type, path);
                assert.equal(answer.headers["cache-control"], "no-store", path);
                assert.match(String(answer.headers["content-security-policy"]), /^sandbox/, path);
            }
        });

        void it("sends a lesson page self-contained", async () => {
            const answer = await get("/lesson/rust/lessons/0002-inline.html");

            assert.equal(answer.status, 200);
            assert.match(String(answer.headers["content-security-policy"]), /^sandbox/);

            const { body } = answer;

            // The quiz widget, a stylesheet, a script and an image of the workspace are in the page.
            assert.doesNotMatch(body, /<script src="[^"]*quiz\.js"/);
            assert.match(body, /<script>[^]*learning\.quiz[^]*<\/script>/);
            assert.match(body, /<style>body\{\}/);
            assert.doesNotMatch(body, /href="\.\.\/assets\/lesson\.css"/);
            assert.match(body, /<script type="module">const s = "<\\\/script>";<\/script>/);
            assert.match(
                body,
                new RegExp(
                    `<img src="data:image/png;base64,${Buffer.from("png").toString("base64")}" alt="pic">`,
                ),
            );

            // What is absolute, missing, or outside the workspace stays as written.
            assert.match(body, /<link rel="stylesheet" href="\.\.\/\.\.\/x\.css">/);
            assert.match(body, /<link rel="stylesheet" href="https:\/\/example\.com\/a\.css">/);
            assert.match(body, /<script src="\.\.\/assets\/missing\.js"><\/script>/);
            assert.match(body, /<img src="\.\.\/assets\/out\/secret\.png">/);
            assert.match(body, /<img src="\.\.\/\.\.\/x\.png">/);
            assert.match(body, /<img src="https:\/\/example\.com\/a\.png">/);
            assert.doesNotMatch(body, /leak|secret\b(?!\.png)|c2VjcmV0/);
        });

        void it("answers 404 for anything that is not a plain file inside the workspace", async () => {
            const paths = [
                "/lesson/rust/../top.html",
                "/lesson/rust/lessons/../../top.html",
                "/lesson/rust/%2e%2e/top.html",
                "/lesson/rust/lessons/%2E%2E/%2e%2e/top.html",
                "/lesson/rust/lessons/..%2f..%2ftop.html",
                "/lesson/rust/%2fetc/hosts",
                "/lesson/rust//etc/hosts",
                "/lesson/rust/lessons%5c..%5c..%5ctop.html",
                "/lesson/rust/lessons/leak.html",
                "/lesson/rust/assets/out/secret.html",
                "/lesson/rust/MISSION.md",
                "/lesson/rust/lessons/",
                "/lesson/rust/lessons",
                "/lesson/rust/lessons/missing.html",
                "/lesson/Rust/lessons/0001-a.html",
                "/lesson/../lesson/rust/lessons/0001-a.html/x",
                "/lesson/rust/lessons/%00.html",
                "/lesson/rust/lessons/%E0%A4%A.html",
                "/lesson/rust",
                "/lesson/missing/lessons/0001-a.html",
                "/other",
                "/",
            ];

            for (const path of paths) {
                const answer = await get(path);

                assert.equal(answer.status, 404, path);
                assert.doesNotMatch(answer.body, /secret|top|# secret/, path);
            }
        });

        void it("answers 405 to anything but GET", async () => {
            for (const method of ["POST", "PUT", "DELETE", "PATCH", "HEAD"]) {
                for (const path of ["/quiz.js", "/lesson/rust/lessons/0001-a.html", "/nothing"]) {
                    const answer = await get(path, method);

                    assert.equal(answer.status, 405, `${method} ${path}`);
                    assert.equal(answer.headers["allow"], "GET");
                }
            }
        });
    });
});
