/**
 * `sidebar.focus` puts the keyboard on the open session's row. The arrows open the next session while the
 * row keeps the keyboard, so the new session's composer must not take it on mount; Enter hands it over.
 *
 * The app runs in a real browser: the keys and the focus are the ones the person sees.
 */

import assert from "node:assert/strict";
import { describe, it } from "node:test";

import { answer, writeEvent } from "../server/http.ts";
import type { SessionSummary, SessionsEvent } from "../shared/protocol.ts";
import { defaultAnswer } from "./fixtures/api-defaults.ts";
import { findChromium, withBrowserApp, type ApiHandler } from "./fixtures/browser.ts";

const FOLDER = "/Users/vantuh/work/cursor";
const LOAD_MS = 30_000;
const SHOWN_MS = 10_000;

const NEWER: SessionSummary = {
    id: 1,
    archived: false,
    name: null,
    title: "newer",
    cwd: FOLDER,
    model: "faux/m1",
    thinkingLevel: "off",
    busy: false,
    activeAt: Date.now(),
    unseen: false,
};
const OLDER: SessionSummary = { ...NEWER, id: 2, title: "older", activeAt: Date.now() - 60_000 };
const SESSIONS: SessionsEvent = { type: "sessions", sessions: [NEWER, OLDER] };

const COMPOSER_FOCUSED = `document.activeElement === document.querySelector("textarea")`;
const rowFocused = (title: string): string =>
    `document.activeElement?.matches(".session-row a[aria-current]") === true && document.activeElement.innerText.includes(${JSON.stringify(title)})`;
/** The prefix, then `s`; a press before the keymap arrives does nothing, so waiting on this presses again. */
const CURSOR_KEY = `(() => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "a", code: "KeyA", ctrlKey: true }));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "s", code: "KeyS" }));

    return ${rowFocused("newer")};
})()`;
const press = (key: string): string =>
    `document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(key)}, code: ${JSON.stringify(key)}, bubbles: true, cancelable: true })), true`;

const api: ApiHandler = (_request, response, url) => {
    if (url.pathname === "/api/health") {
        answer(response, 200, { cwd: FOLDER, home: "/Users/vantuh", model: "faux/m1", session: 1 });

        return;
    }

    if (url.pathname === "/api/sessions/events" || url.pathname === "/api/events") {
        response.writeHead(200, {
            "content-type": "text/event-stream",
            "cache-control": "no-store",
        });
        const frame =
            url.pathname === "/api/events"
                ? {
                      type: "hello",
                      session: Number(url.searchParams.get("session")),
                      entries: [],
                      live: { busy: false, usage: { input: 0, output: 0, cost: 0 } },
                      model: "faux/m1",
                      more: false,
                  }
                : SESSIONS;

        writeEvent(response, `data: ${JSON.stringify(frame)}\n\n`);

        return;
    }

    answer(response, 200, defaultAnswer(url.pathname));
};

void describe("the sidebar cursor", () => {
    void it("switches sessions with the arrows and gives the caret back on Enter", async (t) => {
        const found = await findChromium(t);

        if (found === undefined) {
            return;
        }

        await withBrowserApp(found, api, async (page) => {
            // A desktop window: below `lg` the sidebar is a sheet.
            await page.send("Emulation.setDeviceMetricsOverride", {
                width: 1280,
                height: 800,
                deviceScaleFactor: 1,
                mobile: false,
            });
            await page.open("/?session=1");

            assert.equal(await page.until(COMPOSER_FOCUSED, LOAD_MS), true, "the composer has it");
            assert.equal(await page.until(CURSOR_KEY, SHOWN_MS), true, "the open row has it");

            await page.read(press("ArrowDown"));
            assert.equal(
                await page.until(`location.search === "?session=2"`, SHOWN_MS),
                true,
                "the arrow opens the next session",
            );
            assert.equal(
                await page.until(`document.querySelector("textarea") !== null`, SHOWN_MS),
                true,
            );
            assert.equal(await page.until(rowFocused("older"), SHOWN_MS), true, "its row has it");
            assert.equal(await page.read(COMPOSER_FOCUSED), false, "the composer did not take it");

            await page.read(press("Enter"));
            assert.equal(await page.until(COMPOSER_FOCUSED, SHOWN_MS), true, "Enter hands it over");
            assert.equal(await page.read(`location.search`), "?session=2", "and stays there");
        });
    });
});
