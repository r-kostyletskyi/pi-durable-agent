import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { kiro } from "./kiro.ts";

async function put(path: string, content: string): Promise<void> {
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, content);
}

void describe("kiro source", () => {
    let dir: string;
    let home: string;
    let project: string;
    let previousHome: string | undefined;

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "agent-profiles-kiro-"));
        home = join(dir, "home");
        project = join(dir, "project");
        previousHome = process.env["HOME"];
        process.env["HOME"] = home;
        await mkdir(join(project, "src"), { recursive: true });
    });

    afterEach(async () => {
        process.env["HOME"] = previousHome;
        await rm(dir, { recursive: true, force: true });
    });

    void it("reads an installed global agent whose paths start at the folder holding .kiro", async () => {
        await put(
            join(home, ".kiro/agents/react-dev.json"),
            JSON.stringify({
                name: "react-dev",
                description: "React developer",
                prompt: "file://.kiro/agents/prompts/react-dev.md",
                resources: ["file://.kiro/agents/prompts/react/**/*.md", "file://missing/*.md"],
            }),
        );
        await put(join(home, ".kiro/agents/prompts/react-dev.md"), "You write React.\n");
        await put(join(home, ".kiro/agents/prompts/react/rules/b.md"), "Rule B");
        await put(join(home, ".kiro/agents/prompts/react/a.md"), "Rule A");

        const [profile, ...rest] = await kiro.list(join(project, "src"));

        assert.equal(rest.length, 0);
        assert.equal(profile?.name, "react-dev");
        assert.equal(profile.description, "React developer");

        const text = await profile.instructions();

        assert.ok(text.startsWith("You write React."));
        assert.ok(text.indexOf("Rule A") < text.indexOf("Rule B"), "resources are sorted");
        assert.match(text, /<resource path="[^"]+\/react\/a\.md">\nRule A\n<\/resource>/);
    });

    void it("reads project agents beside their files, Markdown ones and skills, over global ones", async () => {
        await put(
            join(home, ".kiro/agents/dotnet-dev.json"),
            JSON.stringify({ name: "dotnet-dev", prompt: "GLOBAL" }),
        );
        await put(
            join(project, ".kiro/agents/dotnet-dev.json"),
            JSON.stringify({
                name: "dotnet-dev",
                prompt: "file://./prompt/dotnet-dev.md",
                resources: [
                    "file://.kiro/steering/*.md",
                    "skill://.kiro/skills/*/SKILL.md",
                    "file://docs/*.md",
                ],
            }),
        );
        // A prompt file without frontmatter is not an agent of its own.
        await put(join(project, ".kiro/agents/prompt.md"), "not an agent");
        await put(join(project, ".kiro/agents/prompt/dotnet-dev.md"), "PROJECT prompt");
        await put(join(project, "src/docs/workspace.md"), "Workspace doc");
        await put(join(project, ".kiro/steering/style.md"), "Style rule");
        await put(
            join(project, ".kiro/skills/coding/SKILL.md"),
            "---\nname: coding\ndescription: Writes the code.\n---\nBody",
        );
        await put(
            join(project, ".kiro/agents/node.md"),
            "---\nname: nodejs-dev\ndescription: Node developer\n---\nNode prompt",
        );
        await put(join(project, ".kiro/agents/broken.json"), "{ not json");

        const profiles = await kiro.list(join(project, "src"));

        assert.deepEqual(profiles.map((profile) => profile.name).toSorted(), [
            "dotnet-dev",
            "nodejs-dev",
        ]);

        const node = profiles.find((profile) => profile.name === "nodejs-dev");

        assert.equal(node?.description, "Node developer");
        assert.equal(await node.instructions(), "Node prompt");

        const dotnet = profiles.find((profile) => profile.name === "dotnet-dev");
        const text = (await dotnet?.instructions()) ?? "";

        assert.ok(text.startsWith("PROJECT prompt"), "the project agent replaces the global one");
        assert.match(text, /Style rule/);
        assert.match(text, /Workspace doc/, "the session's folder is the last base");
        assert.match(text, /<name>coding<\/name>/);
        assert.doesNotMatch(text, /Body/, "a skill is listed, not inlined");
    });

    void it("names a prompt file it cannot find", async () => {
        await put(
            join(home, ".kiro/agents/lost.json"),
            JSON.stringify({ prompt: "file://nowhere.md" }),
        );

        const [lost] = await kiro.list(project);

        assert.equal(lost?.name, "lost");
        await assert.rejects(lost.instructions(), /prompt file not found: file:\/\/nowhere\.md/);
    });
});
