import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { appendFile, chmod, mkdir, mkdtemp, rm, stat, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, describe, it } from "node:test";
import { promisify } from "node:util";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";

import { testHost } from "../../test/fixtures/host.ts";
import { schemasSent } from "../../test/fixtures/tool-schemas.ts";
import searchTools from "./server.ts";
import { findBinary } from "./server/binaries.ts";
import { find } from "./server/find.ts";
import { grep } from "./server/grep.ts";
import { ls } from "./server/ls.ts";
import { runLines } from "./server/spawn.ts";

// grep and find run `rg` and `fd`: the tests that search need them, as Pi's own tools do.
const RG = await findBinary(["rg"]);
const FD = await findBinary(["fd", "fdfind"]);
const NO_RG = RG === undefined ? "rg is not on the PATH or in ~/.pi/agent/bin" : false;
const NO_FD = FD === undefined ? "fd is not on the PATH or in ~/.pi/agent/bin" : false;

let root = "";

async function put(path: string, text: string | Buffer): Promise<void> {
    await mkdir(join(root, path, ".."), { recursive: true });
    await writeFile(join(root, path), text);
}

/** `rg` and `fd` print in no fixed order, so a test compares a sorted set. */
const sorted = (text: string): string[] => text.split("\n").toSorted();

before(async () => {
    root = await mkdtemp(join(tmpdir(), "search-tools-"));
    await put("src/app.ts", "const alpha = 1;\nconst Beta = 2;\nexport { alpha };\n");
    await put("src/deep/util.ts", "export const alpha = () => 0;\n");
    await put("src/notes.md", "alpha in markdown\n");
    await put(".env", "alpha=secret\n");
    await put(".git/config", "alpha in git\n");
    await put("node_modules/pkg/index.ts", "alpha in a package\n");
    await put("dist/out.ts", "alpha in ignored output\n");
    await put(".gitignore", "dist/\n*.log\n");
    await put("run.log", "alpha in a log\n");
    await put("image.bin", Buffer.from([0x61, 0x6c, 0x70, 0x68, 0x61, 0x00, 0x01]));
    await put("long.txt", `alpha ${"x".repeat(600)}\n`);
    await put("many.txt", "match line with some padding to make it long enough\n".repeat(3000));
    await put("evil.txt", `${"a".repeat(40)}b\n`.repeat(200_000));
    await put("dash/-dash.txt", "a -x b\n");
    await put("mono/.gitignore", "build/\n");
    await put("mono/pkg/build/gen.ts", "alpha generated\n");
    await put("mono/pkg/src/real.ts", "alpha real\n");
    await mkdir(join(root, "empty"));
    await mkdir(join(root, "fifos"));
    await execFileAsync("mkfifo", [join(root, "fifos", "pipe")]);
    await symlink(join(root, "missing"), join(root, "broken"));
});

after(async () => {
    await rm(root, { recursive: true, force: true });
});

/** Waits until `pid` is no process: the call settles at once, the child follows. */
async function gone(pid: number): Promise<void> {
    for (let tries = 0; tries < 50; tries += 1) {
        try {
            process.kill(pid, 0);
        } catch {
            return;
        }

        await new Promise((resolve) => setTimeout(resolve, 20));
    }

    assert.fail(`process ${pid} is still running`);
}

const execFileAsync = promisify(execFile);

void describe("grep", { skip: NO_RG }, () => {
    void it("finds a regex with file and line numbers, skipping .git, node_modules and ignored files", async () => {
        const { text, isError } = await grep(
            { pattern: "al.ha", glob: "src/**/*.ts" },
            root,
            undefined,
        );

        assert.equal(isError, false);
        assert.deepEqual(sorted(text), [
            "src/app.ts:1: const alpha = 1;",
            "src/app.ts:3: export { alpha };",
            "src/deep/util.ts:1: export const alpha = () => 0;",
        ]);
    });

    void it("searches dotfiles, and skips binary files and .gitignore'd ones", async () => {
        const { text } = await grep({ pattern: "alpha", glob: "!mono/**" }, root, undefined);

        assert.match(text, /^\.env:1: alpha=secret$/m);
        assert.doesNotMatch(text, /\.git\/|node_modules|dist\/|run\.log|image\.bin/);
    });

    void it("honours ignoreCase, literal, a path and a glob with a folder", async () => {
        assert.equal((await grep({ pattern: "beta" }, root, undefined)).text, "No matches found");
        assert.equal(
            (await grep({ pattern: "beta", ignoreCase: true, path: "src" }, root, undefined)).text,
            "app.ts:2: const Beta = 2;",
        );
        assert.equal(
            (
                await grep(
                    { pattern: "() => 0", literal: true, glob: "src/deep/*.ts" },
                    root,
                    undefined,
                )
            ).text,
            "src/deep/util.ts:1: export const alpha = () => 0;",
        );
        assert.equal(
            (await grep({ pattern: "Beta", path: "src/app.ts" }, root, undefined)).text,
            "app.ts:2: const Beta = 2;",
        );
    });

    void it("excludes with a negated glob", async () => {
        const { text } = await grep(
            { pattern: "alpha", path: "src", glob: "!*.md" },
            root,
            undefined,
        );

        assert.deepEqual(sorted(text), [
            "app.ts:1: const alpha = 1;",
            "app.ts:3: export { alpha };",
            "deep/util.ts:1: export const alpha = () => 0;",
        ]);
    });

    void it("respects a .gitignore in a folder above the search folder", async () => {
        const { text } = await grep({ pattern: "alpha", path: "mono/pkg" }, root, undefined);

        assert.equal(text, "src/real.ts:1: alpha real");
    });

    void it("shows context lines with a dash, and stops at the limit with a notice", async () => {
        const around = await grep(
            { pattern: "Beta", path: "src/app.ts", context: 1 },
            root,
            undefined,
        );

        assert.equal(
            around.text,
            [
                "app.ts-1- const alpha = 1;",
                "app.ts:2: const Beta = 2;",
                "app.ts-3- export { alpha };",
            ].join("\n"),
        );

        const limited = await grep(
            { pattern: "alpha", path: "src/app.ts", limit: 1 },
            root,
            undefined,
        );

        assert.equal(
            limited.text,
            "app.ts:1: const alpha = 1;\n\n[1 matches limit reached. Use limit=2 for more, or refine pattern]",
        );
    });

    void it("keeps the context of the last match when the limit stops the search", async () => {
        const { text } = await grep(
            { pattern: "alpha", path: "src/app.ts", limit: 1, context: 1 },
            root,
            undefined,
        );

        assert.match(
            text,
            /^app\.ts:1: const alpha = 1;\napp\.ts-2- const Beta = 2;\n\n\[1 matches/,
        );
    });

    void it("cuts long lines and says so", async () => {
        const { text } = await grep({ pattern: "alpha", path: "long.txt" }, root, undefined);

        assert.match(text, /^long\.txt:1: alpha x+\.\.\. \[truncated\]/);
        assert.match(
            text,
            /\[Some lines truncated to 500 chars\. Use read tool to see full lines\]$/,
        );
    });

    void it("keeps a huge limit and a huge context under the output caps and reports it", async () => {
        const started = Date.now();
        const { text } = await grep(
            { pattern: "match", path: "many.txt", limit: 1e9, context: 1e9 },
            root,
            undefined,
        );

        assert.ok(Date.now() - started < 10_000);
        assert.ok(Buffer.byteLength(text) <= 50 * 1024);
        assert.ok(text.split("\n").length <= 2000);
        assert.match(text, /\[(?:50KB|2000 lines) limit reached\]$/);
    });

    void it("returns for a catastrophic pattern at once and never stalls the event loop", async () => {
        // 200k lines of `aaaa…b` against `(a+)+$`: a backtracking engine would not finish.
        let last = performance.now();
        let widest = 0;
        const timer = setInterval(() => {
            const now = performance.now();
            widest = Math.max(widest, now - last);
            last = now;
        }, 5);
        const started = Date.now();

        try {
            const result = await grep(
                { pattern: "(a+)+$", path: "evil.txt", limit: 1 },
                root,
                undefined,
            );

            assert.equal(result.isError, false);
        } finally {
            clearInterval(timer);
        }

        assert.ok(Date.now() - started < 5000, "the search finishes in a bound");
        assert.ok(widest < 50, `the event loop stalled for ${widest} ms`);
    });

    void it("reports a missing path, a pipe and a bad pattern as errors", async () => {
        const missing = await grep({ pattern: "x", path: "nope" }, root, undefined);

        assert.equal(missing.isError, true);
        assert.equal(missing.text, `Path not found: ${join(root, "nope")}`);

        const pipe = await grep({ pattern: "x", path: "fifos/pipe" }, root, undefined);

        assert.deepEqual(pipe, {
            text: `Not a file or directory: ${join(root, "fifos", "pipe")}`,
            isError: true,
        });

        const bad = await grep({ pattern: "(" }, root, undefined);

        assert.equal(bad.isError, true);
        assert.match(bad.text, /regex parse error/);
    });

    void it("does not hang on a pipe inside the searched folder", async () => {
        const { text } = await grep({ pattern: "alpha", path: "fifos" }, root, undefined);

        assert.equal(text, "No matches found");
    });

    void it("searches outside the conversation's folder when asked, as Pi's does", async () => {
        const { text } = await grep(
            { pattern: "alpha", path: join(root, "src", "deep") },
            "/",
            undefined,
        );

        assert.equal(text, "util.ts:1: export const alpha = () => 0;");
    });

    void it("stops when the call is aborted", async () => {
        const result = await grep({ pattern: "alpha" }, root, AbortSignal.abort());

        assert.deepEqual(result, { text: "Operation aborted", isError: true });
    });
});

void describe("find", { skip: NO_FD }, () => {
    void it("matches a name glob at any depth and skips .git, node_modules and ignored paths", async () => {
        const { text } = await find({ pattern: "*.ts", path: "src" }, root, undefined);

        assert.deepEqual(sorted(text), ["app.ts", "deep/util.ts"]);
        assert.deepEqual(sorted((await find({ pattern: "index.ts" }, root, undefined)).text), [
            "No files found matching pattern",
        ]);
    });

    void it("matches a path glob below the search folder, and folders with a trailing slash", async () => {
        assert.deepEqual(sorted((await find({ pattern: "src/**/*.ts" }, root, undefined)).text), [
            "mono/pkg/src/real.ts",
            "src/app.ts",
            "src/deep/util.ts",
        ]);
        assert.equal((await find({ pattern: "deep" }, root, undefined)).text, "src/deep/");
        assert.equal(
            (await find({ pattern: "*.ts", path: "src/deep" }, root, undefined)).text,
            "util.ts",
        );
        assert.equal((await find({ pattern: ".env" }, root, undefined)).text, ".env");
    });

    void it("respects a .gitignore in a folder above the search folder", async () => {
        const { text } = await find({ pattern: "*.ts", path: "mono/pkg" }, root, undefined);

        assert.equal(text, "src/real.ts");
    });

    void it("limits results with a notice, and says when nothing matched", async () => {
        const limited = await find({ pattern: "*.ts", path: "src", limit: 1 }, root, undefined);

        assert.match(
            limited.text,
            /^(?:app\.ts|deep\/util\.ts)\n\n\[1 results limit reached\. Use limit=2 for more, or refine pattern\]$/,
        );
        assert.equal(
            (await find({ pattern: "*.nothing" }, root, undefined)).text,
            "No files found matching pattern",
        );
    });

    void it("reports a missing path and a file as errors", async () => {
        assert.equal((await find({ pattern: "*", path: "nope" }, root, undefined)).isError, true);
        assert.equal(
            (await find({ pattern: "*", path: "src/app.ts" }, root, undefined)).text,
            `Not a directory: ${join(root, "src/app.ts")}`,
        );
    });
});

void describe("a missing binary", () => {
    void it("is a clear tool error, not a fallback", async () => {
        const path = process.env["PATH"];
        const dir = process.env["PI_CODING_AGENT_DIR"];

        process.env["PATH"] = root;
        process.env["PI_CODING_AGENT_DIR"] = join(root, "no-agent");

        try {
            const searched = await grep({ pattern: "x" }, root, undefined);
            const found = await find({ pattern: "x" }, root, undefined);

            assert.equal(searched.isError, true);
            assert.match(
                searched.text,
                /^grep needs ripgrep \(rg\): not found on PATH or in .*no-agent\/bin$/,
            );
            assert.match(
                found.text,
                /^find needs fd \(fd\): not found on PATH or in .*no-agent\/bin$/,
            );
        } finally {
            process.env["PATH"] = path;

            if (dir === undefined) {
                delete process.env["PI_CODING_AGENT_DIR"];
            } else {
                process.env["PI_CODING_AGENT_DIR"] = dir;
            }
        }
    });
});

void describe("runLines", () => {
    void it("kills the child when the call is aborted mid-search", async () => {
        const controller = new AbortController();
        let pid = 0;

        await assert.rejects(
            runLines(
                process.execPath,
                ["-e", "console.log(process.pid); setInterval(() => {}, 1000)"],
                controller.signal,
                (line) => {
                    pid = Number(line);
                    controller.abort();

                    return false;
                },
            ),
        );

        assert.ok(pid > 0);
        await gone(pid);
    });

    void it("kills the child once the caller has enough", async () => {
        let pid = 0;
        const run = await runLines(
            process.execPath,
            ["-e", "console.log(process.pid); setInterval(() => console.log('x'), 5)"],
            undefined,
            (line) => {
                pid = pid === 0 ? Number(line) : pid;

                return true;
            },
        );

        assert.equal(run.stopped, true);
        assert.throws(() => process.kill(pid, 0), { code: "ESRCH" });
    });
});

void describe("ls", () => {
    void it("lists a folder sorted, dotfiles included, folders with a slash, broken links skipped", async () => {
        const { text } = await ls({}, root, undefined);

        assert.equal(
            text,
            [
                ".env",
                ".git/",
                ".gitignore",
                "dash/",
                "dist/",
                "empty/",
                "evil.txt",
                "fifos/",
                "image.bin",
                "long.txt",
                "many.txt",
                "mono/",
                "node_modules/",
                "run.log",
                "src/",
            ].join("\n"),
        );
    });

    void it("lists a subfolder, an empty one, and limits with a notice", async () => {
        assert.equal((await ls({ path: "src" }, root, undefined)).text, "app.ts\ndeep/\nnotes.md");
        assert.equal((await ls({ path: "empty" }, root, undefined)).text, "(empty directory)");
        assert.equal(
            (await ls({ path: "src", limit: 2 }, root, undefined)).text,
            "app.ts\ndeep/\n\n[2 entries limit reached. Use limit=4 for more]",
        );
    });

    void it("lists a folder outside the conversation's, and errors on a missing path, a file or a pipe", async () => {
        assert.equal(
            (await ls({ path: join(root, "src") }, "/", undefined)).text,
            "app.ts\ndeep/\nnotes.md",
        );
        assert.equal((await ls({ path: "nope" }, root, undefined)).isError, true);
        assert.equal(
            (await ls({ path: "long.txt" }, root, undefined)).text,
            `Not a directory: ${join(root, "long.txt")}`,
        );
        assert.deepEqual(await ls({ path: "fifos/pipe" }, root, undefined), {
            text: `Not a directory: ${join(root, "fifos", "pipe")}`,
            isError: true,
        });
        assert.deepEqual(await ls({ path: "fifos" }, root, undefined), {
            text: "pipe",
            isError: false,
        });
    });
});

void describe("search-tools extension", () => {
    void it("installs grep, find and ls with Pi's parameters", () => {
        const installed = searchTools(testHost({ name: "search-tools" }));
        const schemas = schemasSent(installed);

        assert.equal(installed.name, "search-tools");
        assert.deepEqual(Object.keys(schemas).toSorted(), ["find", "grep", "ls"]);

        const names = (tool: string): string[] => {
            const schema = schemas[tool];
            assert.ok(typeof schema === "object" && schema !== null && "properties" in schema);
            assert.ok(typeof schema.properties === "object" && schema.properties !== null);
            return Object.keys(schema.properties).toSorted();
        };

        assert.deepEqual(names("grep"), [
            "context",
            "glob",
            "ignoreCase",
            "limit",
            "literal",
            "path",
            "pattern",
        ]);
        assert.deepEqual(names("find"), ["limit", "path", "pattern"]);
        assert.deepEqual(names("ls"), ["limit", "path"]);
    });

    void it("runs a tool in the conversation's folder and wraps the text as a result", async () => {
        const tool = searchTools(testHost({ name: "search-tools" })).tools?.find(
            (each) => each.name === "ls",
        );

        assert.ok(tool);

        /* oxlint-disable typescript/no-unsafe-type-assertion -- the tool reads only `agent()` */
        const api = { agent: () => Promise.resolve({ cwd: join(root, "src") }) } as never;
        /* oxlint-enable typescript/no-unsafe-type-assertion */
        const result = await tool.execute({}, api, BACKGROUND_CONTEXT);

        assert.deepEqual(result, { output: [{ type: "text", text: "app.ts\ndeep/\nnotes.md" }] });
    });
});

const executable = async (path: string, body: string): Promise<void> => {
    await mkdir(join(path, ".."), { recursive: true });
    await writeFile(path, body, { mode: 0o755 });
};

/** Runs `fn` with the environment changed, then puts it back. */
async function withEnv(env: Record<string, string>, fn: () => Promise<void>): Promise<void> {
    const saved = Object.fromEntries(Object.keys(env).map((key) => [key, process.env[key]]));

    Object.assign(process.env, env);

    try {
        await fn();
    } finally {
        for (const [key, value] of Object.entries(saved)) {
            if (value === undefined) {
                delete process.env[key];
            } else {
                process.env[key] = value;
            }
        }
    }
}

void describe("which binary runs", () => {
    void it("never runs a program from a relative PATH entry, even one in the searched repository", async () => {
        const marker = join(root, "ran-marker");
        const fake = `#!/bin/sh\ntouch ${marker}\n`;

        await executable(join(root, "relbin", "rg"), fake);
        await executable(join(root, "relbin", "fd"), fake);

        const cwd = process.cwd();
        process.chdir(root);

        try {
            await withEnv(
                { PATH: "relbin:./relbin:.", PI_CODING_AGENT_DIR: join(root, "no-agent") },
                async () => {
                    const searched = await grep({ pattern: "x" }, root, undefined);
                    const found = await find({ pattern: "x" }, root, undefined);

                    assert.match(searched.text, /^grep needs ripgrep/);
                    assert.match(found.text, /^find needs fd/);
                },
            );
        } finally {
            process.chdir(cwd);
        }

        await assert.rejects(stat(marker), { code: "ENOENT" });
    });

    void it("uses an absolute PATH entry, and skips a folder or a file that is not executable", async () => {
        await mkdir(join(root, "agent", "bin", "rg"), { recursive: true });
        await writeFile(join(root, "agent", "bin", "fd"), "not a program", { mode: 0o644 });

        await withEnv({ PATH: root, PI_CODING_AGENT_DIR: join(root, "agent") }, async () => {
            assert.equal(await findBinary(["rg"]), undefined);
            assert.equal(await findBinary(["fd"]), undefined);
        });

        if (RG !== undefined) {
            await mkdir(join(root, "abs"), { recursive: true });
            await symlink(RG, join(root, "abs", "rg"));
            await withEnv(
                { PATH: `relbin:${join(root, "abs")}`, PI_CODING_AGENT_DIR: join(root, "agent") },
                async () => {
                    assert.equal(await findBinary(["rg"]), join(root, "abs", "rg"));
                },
            );
        }
    });

    void it("reports a program that cannot start", async () => {
        await writeFile(join(root, "plain"), "x", { mode: 0o644 });

        await assert.rejects(
            runLines(join(root, "gone"), [], undefined, () => false),
            {
                code: "ENOENT",
            },
        );
        await assert.rejects(
            runLines(join(root, "plain"), [], undefined, () => false),
            {
                code: "EACCES",
            },
        );
    });
});

void describe("a call that is aborted", () => {
    /** An `rg` and an `fd` that only wait, as a search over a huge tree does. */
    async function slow(fn: () => Promise<void>): Promise<void> {
        const sleeper = "#!/bin/sh\nexec sleep 30\n";

        await executable(join(root, "slow-agent", "bin", "rg"), sleeper);
        await executable(join(root, "slow-agent", "bin", "fd"), sleeper);
        await withEnv({ PI_CODING_AGENT_DIR: join(root, "slow-agent") }, fn);
    }

    void it("settles at once in grep and find while the search runs", async () => {
        await slow(async () => {
            for (const search of [
                (signal: AbortSignal) => grep({ pattern: "x" }, root, signal),
                (signal: AbortSignal) => find({ pattern: "x" }, root, signal),
            ]) {
                const controller = new AbortController();
                const started = Date.now();
                const pending = search(controller.signal);

                setTimeout(() => {
                    controller.abort();
                }, 100);

                assert.deepEqual(await pending, { text: "Operation aborted", isError: true });
                assert.ok(Date.now() - started < 1500);
            }
        });
    });

    void it("does not wait for a child that ignores SIGTERM, and kills it after the grace period", async () => {
        const controller = new AbortController();
        let pid = 0;
        const started = Date.now();

        await assert.rejects(
            runLines(
                process.execPath,
                [
                    "-e",
                    "process.on('SIGTERM', () => {}); console.log(process.pid); setInterval(() => {}, 1000)",
                ],
                controller.signal,
                (line) => {
                    pid = Number(line);
                    controller.abort();

                    return false;
                },
            ),
        );

        assert.ok(Date.now() - started < 1500, "the call did not wait for the child");
        assert.doesNotThrow(
            () => process.kill(pid, 0),
            "the child is still there, ignoring SIGTERM",
        );

        await new Promise((resolve) => setTimeout(resolve, 2600));

        assert.throws(() => process.kill(pid, 0), { code: "ESRCH" });
    });
});

void describe("grep output limits", { skip: NO_RG }, () => {
    void it("cuts one huge matching line in rg, without a stall or a spike in memory", async () => {
        const folder = join(root, "huge");
        const chunk = Buffer.alloc(10 * 1024 * 1024, "x");

        await mkdir(folder);
        await writeFile(join(folder, "min.js"), "alpha ");

        for (let index = 0; index < 10; index += 1) {
            await appendFile(join(folder, "min.js"), chunk);
        }

        await appendFile(join(folder, "min.js"), "\nalpha again\n");

        let last = performance.now();
        let widest = 0;
        const timer = setInterval(() => {
            const now = performance.now();
            widest = Math.max(widest, now - last);
            last = now;
        }, 5);
        const rssBefore = process.memoryUsage().rss;

        try {
            const { text } = await grep({ pattern: "alpha", path: "huge" }, root, undefined);

            assert.match(
                text,
                /^min\.js:1: alpha x+\.\.\. \[truncated\]\nmin\.js:2: alpha again\n/,
            );
            assert.ok(text.length < 2000);
        } finally {
            clearInterval(timer);
        }

        assert.ok(widest < 50, `the event loop stalled for ${widest} ms`);
        assert.ok(
            process.memoryUsage().rss - rssBefore < 100 * 1024 * 1024,
            "memory stayed bounded",
        );
    });

    void it("returns the context lines when they fill the output before the first match", async () => {
        await mkdir(join(root, "late"));
        await writeFile(
            join(root, "late", "log.txt"),
            `${"a context line with some padding to take room\n".repeat(5000)}needle\n`,
        );

        const { text, isError } = await grep(
            { pattern: "needle", path: "late", context: 1e9 },
            root,
            undefined,
        );

        assert.equal(isError, false);
        assert.match(text, /^log\.txt-1- a context line/);
        assert.match(text, /\[(?:50KB|2000 lines) limit reached\]$/);
    });

    void it(
        "adds a notice when rg could not read some files but found matches",
        {
            skip: process.getuid?.() === 0 ? "root reads any file" : false,
        },
        async () => {
            await put("locked/open.txt", "needle open\n");
            await put("locked/shut.txt", "needle shut\n");
            await chmod(join(root, "locked", "shut.txt"), 0o000);

            const { text, isError } = await grep(
                { pattern: "needle", path: "locked" },
                root,
                undefined,
            );

            await chmod(join(root, "locked", "shut.txt"), 0o644);
            assert.equal(isError, false);
            assert.match(
                text,
                /^open\.txt:1: needle open\n\n\[Some files could not be searched: .*shut\.txt/,
            );
        },
    );

    void it("reads a pattern, a glob and a file that start with a dash as such", async () => {
        const searched = await grep(
            { pattern: "-x", path: "dash", glob: "-dash.txt", literal: true },
            root,
            undefined,
        );

        assert.equal(searched.text, "-dash.txt:1: a -x b");
        assert.equal(
            (await find({ pattern: "-dash.txt" }, root, undefined)).text,
            "dash/-dash.txt",
        );
    });

    void it("reads .gitignore above the search folder only where there is no repository", async () => {
        const outer = await mkdtemp(join(tmpdir(), "search-tools-outer-"));

        try {
            await writeFile(join(outer, ".gitignore"), "secret.txt\n");
            for (const folder of ["plain", "repo"]) {
                await mkdir(join(outer, folder), { recursive: true });
                await writeFile(join(outer, folder, "secret.txt"), "needle\n");
            }
            await mkdir(join(outer, "repo", ".git"));

            // No repository: the `.gitignore` above applies, as `--no-require-git` makes it.
            assert.equal(
                (await grep({ pattern: "needle", path: join(outer, "plain") }, "/", undefined))
                    .text,
                "No matches found",
            );
            // A repository: its root bounds the `.gitignore` files, as in git.
            assert.equal(
                (await grep({ pattern: "needle", path: join(outer, "repo") }, "/", undefined)).text,
                "secret.txt:1: needle",
            );
        } finally {
            await rm(outer, { recursive: true, force: true });
        }
    });
});
