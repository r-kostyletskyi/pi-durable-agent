// Test: which key press opens the terminal's find bar, per platform.

import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { isFindKey } from "./find-key.ts";

const press = (modifiers: Partial<Parameters<typeof isFindKey>[0]>) => ({
    type: "keydown",
    code: "KeyF",
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    ...modifiers,
});

void describe("isFindKey", () => {
    void it("is ⌘F on macOS, and leaves Ctrl+F to the shell", () => {
        assert.equal(isFindKey(press({ metaKey: true }), true), true);
        assert.equal(isFindKey(press({ ctrlKey: true }), true), false);
        assert.equal(isFindKey(press({ ctrlKey: true, shiftKey: true }), true), false);
        assert.equal(isFindKey(press({ metaKey: true, shiftKey: true }), true), false);
    });

    void it("is Ctrl+Shift+F elsewhere, and leaves Ctrl+F to the shell", () => {
        assert.equal(isFindKey(press({ ctrlKey: true, shiftKey: true }), false), true);
        assert.equal(isFindKey(press({ ctrlKey: true }), false), false);
        assert.equal(isFindKey(press({ metaKey: true }), false), false);
    });

    void it("ignores another key, a key release and Alt", () => {
        assert.equal(isFindKey(press({ metaKey: true, code: "KeyG" }), true), false);
        assert.equal(isFindKey(press({ metaKey: true, type: "keyup" }), true), false);
        assert.equal(isFindKey(press({ metaKey: true, altKey: true }), true), false);
    });
});
