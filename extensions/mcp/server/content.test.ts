import assert from "node:assert/strict";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, it } from "node:test";

import { modelContent } from "./content.ts";

void describe("modelContent", () => {
    void it("keeps a short result as it is and writes nothing", async () => {
        const dir = join(await mkdtemp(join(tmpdir(), "mcp-content-")), "out");

        try {
            const content = await modelContent(
                "echo",
                { content: [{ type: "text", text: "hi" }] },
                dir,
            );

            assert.deepEqual(content, [{ type: "text", text: "hi" }]);
            await assert.rejects(readFile(dir), { code: "ENOENT" });
        } finally {
            await rm(join(dir, ".."), { recursive: true, force: true });
        }
    });

    void it("cuts a long result in the middle and saves the whole text where the model can read it", async () => {
        const root = await mkdtemp(join(tmpdir(), "mcp-content-"));
        const text = `start\n${"x".repeat(100_000)}\nend`;

        try {
            const content = await modelContent(
                "echo",
                { content: [{ type: "text", text }] },
                join(root, "out"),
            );
            const shown = content[0]?.type === "text" ? content[0].text : "";
            const path = /\[Full output: (.+?) \(/.exec(shown)?.[1];

            assert.ok(shown.length < 25_000);
            assert.match(shown, /^Warning: truncated output/);
            assert.match(shown, /start/);
            assert.match(shown, /end/);
            assert.ok(path !== undefined && path.startsWith(join(root, "out")));
            assert.equal(await readFile(path, "utf8"), text);
        } finally {
            await rm(root, { recursive: true, force: true });
        }
    });
});
