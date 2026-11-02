import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { readProfiles } from "./profiles.ts";

void describe("readProfiles skills", () => {
    let dir: string;
    let user: string;

    /** The `skills` of a profile whose frontmatter has the given lines after name and description. */
    async function skillsOf(lines: string): Promise<string[] | undefined> {
        await writeFile(
            join(user, "agent.md"),
            `---\nname: agent\ndescription: An agent\n${lines}---\n\nBody.\n`,
        );

        return (await readProfiles(dir, user)).get("agent")?.skills;
    }

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "subagents-profiles-"));
        user = join(dir, "agents");
        await mkdir(user);
    });

    afterEach(async () => {
        await rm(dir, { recursive: true, force: true });
    });

    void it("is empty when the line is absent, empty or none", async () => {
        assert.deepEqual(await skillsOf(""), []);
        assert.deepEqual(await skillsOf("skills:\n"), []);
        assert.deepEqual(await skillsOf('skills: ""\n'), []);
        assert.deepEqual(await skillsOf("skills: none\n"), []);
        assert.deepEqual(await skillsOf("skills: None\n"), []);
        assert.deepEqual(await skillsOf("skills: []\n"), []);
    });

    void it("reads a comma-separated string, trimmed, without empty names", async () => {
        assert.deepEqual(await skillsOf("skills: tdd\n"), ["tdd"]);
        assert.deepEqual(await skillsOf("skills:   tdd ,  pr,, review  \n"), [
            "tdd",
            "pr",
            "review",
        ]);
    });

    void it("reads a YAML list, inline or over lines", async () => {
        assert.deepEqual(await skillsOf("skills: [tdd, pr]\n"), ["tdd", "pr"]);
        assert.deepEqual(await skillsOf("skills:\n  - tdd\n  - ' pr '\n  - ''\n"), ["tdd", "pr"]);
    });

    void it("drops repeated names and keeps the order of the first", async () => {
        assert.deepEqual(await skillsOf("skills: b, a, b, c, a\n"), ["b", "a", "c"]);
        assert.deepEqual(await skillsOf("skills: [b, a, b]\n"), ["b", "a"]);
    });

    void it("takes values that are not text or a list of text as none", async () => {
        assert.deepEqual(await skillsOf("skills: 7\n"), []);
        assert.deepEqual(await skillsOf("skills: true\n"), []);
        assert.deepEqual(await skillsOf("skills:\n  a: b\n"), []);
        assert.deepEqual(await skillsOf("skills: [1, 2]\n"), []);
        assert.deepEqual(await skillsOf("skills: [tdd, 2]\n"), ["tdd"]);
    });
});
