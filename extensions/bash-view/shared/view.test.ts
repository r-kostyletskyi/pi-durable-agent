import assert from "node:assert/strict";
import { it } from "node:test";

import { commandView } from "./view.ts";

void it("hands a client the layout and a panel row per command, in names it maps to its own look", () => {
    const view = commandView(
        "# build\npnpm build > /tmp/build.log 2>&1 && rm -rf dist || echo failed-to-clean-the-dist-folder",
    );

    assert.equal(
        view.formatted,
        "# build\npnpm build > /tmp/build.log 2>&1 &&\n  rm -rf dist ||\n  echo failed-to-clean-the-dist-folder",
    );
    assert.deepEqual(view.panels, [
        { kind: "comment", text: "# build" },
        {
            kind: "command",
            text: "pnpm build",
            depth: 0,
            look: { icon: "package", tone: "command-package" },
            redirects: ["writes /tmp/build.log", "errors into output"],
            join: { words: "if it succeeds", depth: 1 },
        },
        {
            kind: "command",
            text: "rm -rf dist",
            depth: 1,
            look: { icon: "trash-2", tone: "danger" },
            redirects: [],
            join: { words: "if it fails", depth: 1 },
        },
        {
            kind: "command",
            text: "echo failed-to-clean-the-dist-folder",
            depth: 1,
            look: { icon: "message-square", tone: "faint" },
            redirects: [],
            join: null,
        },
    ]);
});

void it("leaves a command that does not parse as written, with no panels", () => {
    assert.deepEqual(commandView("echo 'open"), { formatted: "echo 'open", panels: null });
});
