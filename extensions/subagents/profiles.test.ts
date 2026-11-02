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

    void it("is absent when there is no skills line, so the child lists every skill", async () => {
        assert.equal(await skillsOf(""), undefined);
    });

    void it("is empty for none, an empty value or an empty list", async () => {
        assert.deepEqual(await skillsOf("skills:\n"), []);
        assert.deepEqual(await skillsOf("skills: none\n"), []);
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
});
