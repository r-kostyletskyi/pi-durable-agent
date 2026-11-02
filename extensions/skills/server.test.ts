import assert from "node:assert/strict";
import { mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import type { PromptInput } from "@earendil-works/pi-durable";

import { ActionError, type Host } from "../../server/sdk.ts";
import { parseView } from "./refs.ts";
import type { SkillsView } from "./refs.ts";
import skills, { actions } from "./server.ts";

function hostFor(dir: string, cwd: string): Host {
    return {
        name: "skills",
        cwd,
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
        sessionOwner: () => Promise.resolve(undefined),
        setSessionTitle: () => Promise.resolve(),
        readDoc: (doc) => Promise.resolve(doc.definition.initial()),
        setSessionMark: () => undefined,
        notifySessionChanged: () => undefined,
    };
}

/** What the section reads of a prompt build: the folder and the tool names. */
function inputFor(cwd: string, tools: readonly string[], conversationId = "1"): PromptInput {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the section reads only `conversationId`, `agent.cwd` and `agent.tools`, which the harness would brand
    return {
        conversationId,
        agent: { cwd, tools: tools.map((name) => ({ name })) },
    } as unknown as PromptInput;
}

async function prompt(
    host: Host,
    cwd: string,
    tools: readonly string[] = ["read"],
    conversationId = "1",
): Promise<string | undefined> {
    const found = (skills(host).sections ?? []).find((each) => each.key === "skills");

    assert.ok(found, "the extension installs a `skills` section");

    return await found.render(inputFor(cwd, tools, conversationId), BACKGROUND_CONTEXT);
}

async function call(
    host: Host,
    name: "list" | "setMode",
    args?: unknown,
    cwd: string | null = host.cwd,
): Promise<SkillsView> {
    const action = actions(host)[name];

    assert.ok(action);

    return parseView(await action({ args, session: cwd === null ? null : { id: 1, cwd } }));
}

async function addSkill(
    cwd: string,
    name: string,
    body: string,
    extra: string[] = [],
): Promise<void> {
    const folder = join(cwd, ".agents", "skills", name);

    await mkdir(folder, { recursive: true });
    await writeFile(
        join(folder, "SKILL.md"),
        ["---", `name: ${name}`, `description: About ${name}`, ...extra, "---", body, ""].join(
            "\n",
        ),
    );
}

void describe("skills", () => {
    let root = "";
    let dataDir = "";
    let cwd = "";
    let host: Host;
    const saved = { HOME: process.env["HOME"], AGENT: process.env["PI_CODING_AGENT_DIR"] };

    beforeEach(async () => {
        root = await mkdtemp(join(tmpdir(), "skills-ext-"));
        dataDir = join(root, "data");
        cwd = join(root, "project");
        await mkdir(dataDir);
        await mkdir(cwd);
        // Pi reads `~/.pi/agent` and `~/.agents/skills`: point both at the temporary folder, so the
        // real skills of whoever runs the tests are neither seen nor touched.
        process.env["HOME"] = join(root, "home");
        process.env["PI_CODING_AGENT_DIR"] = join(root, "agent");
        host = hostFor(dataDir, cwd);
    });

    afterEach(async () => {
        for (const [key, value] of [
            ["HOME", saved.HOME],
            ["PI_CODING_AGENT_DIR", saved.AGENT],
        ] as const) {
            if (value === undefined) {
                delete process.env[key];
            } else {
                process.env[key] = value;
            }
        }

        await rm(root, { recursive: true, force: true });
    });

    void it("defaults to manual for disable-model-invocation: true, else auto", async () => {
        await addSkill(cwd, "plain", "Plain body.");
        await addSkill(cwd, "hidden", "Hidden body.", ["disable-model-invocation: true"]);

        const view = await call(host, "list");
        const modes = Object.fromEntries(view.skills.map((each) => [each.name, each]));

        assert.equal(modes["plain"]?.mode, "auto");
        assert.equal(modes["plain"]?.defaultMode, "auto");
        assert.equal(modes["plain"]?.source, "project");
        assert.equal(modes["hidden"]?.mode, "manual");
        assert.equal(modes["hidden"]?.defaultMode, "manual");
    });

    void it("lists an auto skill, leaves a manual one out and includes the body of an always one", async () => {
        await addSkill(cwd, "listed", "Listed body.");
        await addSkill(cwd, "silent", "Silent body.");
        await addSkill(cwd, "constant", "Constant body.");

        await call(host, "setMode", { name: "silent", mode: "manual" });
        await call(host, "setMode", { name: "constant", mode: "always" });

        const text = (await prompt(host, cwd)) ?? "";

        assert.match(text, /<name>listed<\/name>/);
        assert.doesNotMatch(text, /<name>silent<\/name>/);
        assert.doesNotMatch(text, /Silent body\./);
        assert.doesNotMatch(text, /<name>constant<\/name>/);
        assert.match(
            text,
            /<skill name="constant" location="[^"]*constant\/SKILL\.md">\nReferences are relative to [^\n]*constant\.\n\nConstant body\.\n<\/skill>/,
        );
        assert.doesNotMatch(text, /description: About constant/);
    });

    void it("offers a skill that is manual by default once it is set to auto", async () => {
        await addSkill(cwd, "hidden", "Hidden body.", ["disable-model-invocation: true"]);

        assert.equal(await prompt(host, cwd), undefined);

        await call(host, "setMode", { name: "hidden", mode: "auto" });

        assert.match((await prompt(host, cwd)) ?? "", /<name>hidden<\/name>/);
    });

    void it("renders nothing for a conversation that has an owner, and the list for one that has none", async () => {
        await addSkill(cwd, "listed", "Listed body.");
        await addSkill(cwd, "constant", "Constant body.");
        await call(host, "setMode", { name: "constant", mode: "always" });

        // Conversation 7 is a subagent's: session 3 started it.
        const owned: Host = {
            ...host,
            sessionOwner: (id) => Promise.resolve(id === 7 ? 3 : undefined),
        };

        assert.equal(await prompt(owned, cwd, ["read"], "7"), undefined);

        const top = (await prompt(owned, cwd, ["read"], "3")) ?? "";

        assert.match(top, /<name>listed<\/name>/);
        assert.match(top, /Constant body\./);
    });

    void it("adds no section when nothing is to be shown", async () => {
        await addSkill(cwd, "silent", "Silent body.");
        await call(host, "setMode", { name: "silent", mode: "manual" });

        assert.equal(await prompt(host, cwd), undefined);
    });

    void it("removes the key when a skill goes back to its default", async () => {
        await addSkill(cwd, "one", "One.");
        await addSkill(cwd, "two", "Two.", ["disable-model-invocation: true"]);

        await call(host, "setMode", { name: "one", mode: "always" });
        await call(host, "setMode", { name: "two", mode: "always" });

        assert.deepEqual(JSON.parse(await readFile(join(dataDir, "skills.json"), "utf8")), {
            modes: { one: "always", two: "always" },
        });

        await call(host, "setMode", { name: "one", mode: "auto" });
        const view = await call(host, "setMode", { name: "two", mode: "manual" });

        assert.deepEqual(JSON.parse(await readFile(join(dataDir, "skills.json"), "utf8")), {
            modes: {},
        });
        assert.deepEqual(
            view.skills.map((each) => [each.name, each.mode]),
            [
                ["one", "auto"],
                ["two", "manual"],
            ],
        );
    });

    void it("refuses an unknown mode or an empty name and leaves the file as it was", async () => {
        await addSkill(cwd, "one", "One.");
        await call(host, "setMode", { name: "one", mode: "always" });

        const before = await readFile(join(dataDir, "skills.json"), "utf8");

        for (const args of [
            { name: "one", mode: "sometimes" },
            { name: "one" },
            { name: "", mode: "auto" },
            { name: "   ", mode: "auto" },
            { mode: "auto" },
            undefined,
        ]) {
            await assert.rejects(call(host, "setMode", args), ActionError);
        }

        assert.equal(await readFile(join(dataDir, "skills.json"), "utf8"), before);
    });

    void it("falls back to the defaults for a broken file, and for one bad value", async () => {
        await addSkill(cwd, "one", "One.");
        await addSkill(cwd, "two", "Two.");

        await writeFile(join(dataDir, "skills.json"), "{ not json");
        assert.deepEqual(
            (await call(host, "list")).skills.map((each) => each.mode),
            ["auto", "auto"],
        );

        await writeFile(
            join(dataDir, "skills.json"),
            JSON.stringify({ modes: { one: "sometimes", two: "always" } }),
        );
        assert.deepEqual(
            (await call(host, "list")).skills.map((each) => each.mode),
            ["auto", "always"],
        );

        await writeFile(join(dataDir, "skills.json"), JSON.stringify(["one"]));
        assert.deepEqual(
            (await call(host, "list")).skills.map((each) => each.mode),
            ["auto", "auto"],
        );
    });

    void it("adds no section without a read or bash tool", async () => {
        await addSkill(cwd, "one", "One.");
        await addSkill(cwd, "two", "Two.");
        await call(host, "setMode", { name: "one", mode: "always" });

        assert.equal(await prompt(host, cwd, ["edit"]), undefined);
        assert.match((await prompt(host, cwd, ["bash"])) ?? "", /Use bash to load a skill's file/);
        assert.match((await prompt(host, cwd, ["read"])) ?? "", /<skill name="one"/);
    });

    void it("lists the skills of the session's folder, and of the app's folder with no session", async () => {
        const other = join(root, "other");

        await mkdir(other);
        await addSkill(cwd, "here", "Here.");
        await addSkill(other, "there", "There.");

        assert.deepEqual(
            (await call(host, "list", undefined, other)).skills.map((each) => each.name),
            ["there"],
        );
        assert.deepEqual(
            (await call(host, "list", undefined, null)).skills.map((each) => each.name),
            ["here"],
        );
    });

    void it("reports a skill name found twice as a collision with the winner and the hidden file", async () => {
        await addSkill(cwd, "twin", "Project twin.");
        await mkdir(join(root, "home", ".agents", "skills", "twin"), { recursive: true });
        await writeFile(
            join(root, "home", ".agents", "skills", "twin", "SKILL.md"),
            "---\nname: twin\ndescription: Home twin\n---\nHome twin.\n",
        );

        const view = await call(host, "list");
        const problem = view.problems.find((each) => each.kind === "collision");

        assert.equal(view.skills.length, 1);
        assert.match(view.skills[0]?.filePath ?? "", /project\/\.agents\/skills\/twin\/SKILL\.md$/);
        assert.match(problem?.message ?? "", /twin/);
        assert.match(
            problem?.message ?? "",
            /project\/\.agents.* is used, .*home\/\.agents.* is hidden/,
        );
        assert.match(problem?.path ?? "", /home\/\.agents\/skills\/twin\/SKILL\.md$/);
    });

    void it("tells a skill under home from one under the folder", async () => {
        await mkdir(join(root, "home", ".agents", "skills", "mine"), { recursive: true });
        await writeFile(
            join(root, "home", ".agents", "skills", "mine", "SKILL.md"),
            "---\nname: mine\ndescription: Mine\n---\nMine.\n",
        );

        assert.equal((await call(host, "list")).skills[0]?.source, "user");
    });
});
