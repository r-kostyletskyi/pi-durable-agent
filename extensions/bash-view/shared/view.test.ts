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
            embedded: [],
            redirects: ["writes /tmp/build.log", "errors into output"],
            join: { words: "if it succeeds", depth: 1 },
        },
        {
            kind: "command",
            text: "rm -rf dist",
            embedded: [],
            depth: 1,
            look: { icon: "trash-2", tone: "danger" },
            redirects: [],
            join: { words: "if it fails", depth: 1 },
        },
        {
            kind: "command",
            text: "echo failed-to-clean-the-dist-folder",
            embedded: [],
            depth: 1,
            look: { icon: "message-square", tone: "faint" },
            redirects: [],
            join: null,
        },
    ]);
});

void it("leaves a command that does not parse as written, with no panels", () => {
    assert.deepEqual(commandView("echo 'open"), {
        formatted: "echo 'open",
        embedded: { raw: [], formatted: [] },
        panels: null,
    });
});

void it("says where interpreter code sits in each text a client draws", () => {
    const command =
        "cd /tmp && python3 -c 'print(1)' > out.txt && echo done-with-the-python-script-here";
    const view = commandView(command);
    const at = (text: string, code: string) => ({
        pos: text.indexOf(code),
        end: text.indexOf(code) + code.length,
        lang: "python",
    });

    assert.deepEqual(view.embedded.raw, [at(command, "print(1)")]);
    assert.deepEqual(view.embedded.formatted, [at(view.formatted, "print(1)")]);
    const row = view.panels?.find(
        (each) => each.kind === "command" && each.text.startsWith("python3"),
    );

    assert.ok(row?.kind === "command");
    assert.deepEqual(row.embedded, [at(row.text, "print(1)")]);
});
