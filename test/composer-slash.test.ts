import assert from "node:assert/strict";
import { it } from "node:test";

import type { Candidate } from "../web/src/composer/completion/candidate.ts";
import { listClosed, wholePick } from "../web/src/composer/completion/pick-rules.ts";
import {
    afterEdit,
    opening,
    pickerFilter,
    pickerText,
    placeSkill,
} from "../web/src/composer/completion/skill-picker.ts";
import { slashTrigger } from "../web/src/composer/completion/slash-trigger.ts";

/** The two whole-text candidates a pick can start from; the list builds the same shapes. */
const newCommand: Candidate = {
    label: "/new",
    description: "",
    insert: "/new",
    instant: "new",
};
const skill: Candidate = { label: "/skill:review", description: "", insert: "/skill:review " };

void it("only the whole text as a slash word asks for commands and skills", () => {
    assert.equal(slashTrigger("/"), "");
    assert.equal(slashTrigger("/Ne"), "ne");
    assert.equal(slashTrigger("/skill:rev"), "rev");
});

void it("a slash anywhere else in a draft asks for nothing", () => {
    assert.equal(slashTrigger("check /tmp"), undefined);
    assert.equal(slashTrigger("fix /review now"), undefined);
    assert.equal(slashTrigger("a line ending in /"), undefined);
    assert.equal(slashTrigger("src/ui"), undefined);
    assert.equal(slashTrigger("/new now"), undefined);
});

void it("the picker shows `/ ` in front of the draft and reads its filter from the text", () => {
    assert.equal(pickerText("fix the bug"), "/ fix the bug");
    assert.equal(pickerFilter("/ fix the bug", "fix the bug"), "");
    assert.equal(pickerFilter("/Re fix the bug", "fix the bug"), "re");
    assert.equal(pickerFilter("/my-skill fix the bug", "fix the bug"), "my-skill");
});

void it("the picker ends when the text stops being `/` + filter + original", () => {
    assert.equal(pickerFilter("fix the bug", "fix the bug"), undefined);
    assert.equal(pickerFilter(" / fix the bug", "fix the bug"), undefined);
    assert.equal(pickerFilter("/re view fix the bug", "fix the bug"), undefined);
    assert.equal(pickerFilter("/ fix the bugs", "fix the bug"), undefined);
});

void it("an edit that breaks the picker gives the original back; one that keeps it stays", () => {
    assert.equal(afterEdit(" fix the bug", "fix the bug"), "fix the bug");
    assert.equal(afterEdit("/r fix the bug", "fix the bug"), "/r fix the bug");
    assert.equal(afterEdit("", "fix the bug"), "");
});

void it("asking to open the list: empty writes `/`, a `/word` shows its list again, text opens the picker", () => {
    assert.deepEqual(opening(""), { kind: "slash" });
    assert.deepEqual(opening("/"), { kind: "again" });
    assert.deepEqual(opening("/new"), { kind: "again" });
    assert.deepEqual(opening("hello"), { kind: "picker", text: "hello" });
    assert.deepEqual(opening("mode"), { kind: "picker", text: "mode" });
    assert.deepEqual(opening("/new now"), { kind: "picker", text: "/new now" });
});

void it("a picked skill goes first and the draft becomes its request", () => {
    assert.deepEqual(placeSkill("fix the bug", "/skill:x "), {
        text: "/skill:x fix the bug",
        caret: 9,
    });
    assert.deepEqual(placeSkill("mode", "/skill:x "), { text: "/skill:x mode", caret: 9 });
});

void it("a skill the draft already starts with is replaced, not stacked", () => {
    assert.equal(placeSkill("/skill:old fix it", "/skill:x ").text, "/skill:x fix it");
});

void it("a pick that cannot run leaves its own text closed, so the list does not offer it again", () => {
    const kept = wholePick(newCommand, false);

    assert.deepEqual(kept, { text: "/new", dismissed: "/new" });
    assert.ok("text" in kept && listClosed(kept.text, kept.dismissed));
    // Any other text opens it again, and so does the same text after the dismissal is gone.
    assert.equal(listClosed("/ne", kept.dismissed), false);
    assert.equal(listClosed("/new", null), false);
});

void it("an instant command with nothing attached runs at once; a skill is inserted and closed", () => {
    assert.deepEqual(wholePick(newCommand, true), { run: "new" });
    assert.deepEqual(wholePick(skill, true), {
        text: "/skill:review ",
        dismissed: "/skill:review ",
    });
});
