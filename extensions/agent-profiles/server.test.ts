import assert from "node:assert/strict";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import type { Extension, PromptInput } from "@earendil-works/pi-durable";

import { ActionError, type Host, type SessionGoneListener } from "../../server/sdk.ts";
import { testHost } from "../../test/fixtures/host.ts";
import agentProfiles, { actions } from "./server.ts";

/** Only the fields the section reads are filled in. */
function input(conversation: number, cwd: string): PromptInput {
    // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- a real request carries more than a section reads
    return { conversationId: conversation, agent: { cwd } } as unknown as PromptInput;
}

async function render(extension: Extension, conversation: number, cwd: string) {
    const first = extension.sections?.[0];

    assert.ok(first !== undefined, "the extension installs no section");

    return await first.render(input(conversation, cwd), BACKGROUND_CONTEXT);
}

void describe("agent-profiles", () => {
    let dir: string;
    let previousHome: string | undefined;
    let gone: SessionGoneListener[];
    let changed: number[];
    let host: Host;

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "agent-profiles-"));
        previousHome = process.env["HOME"];
        process.env["HOME"] = dir;
        await mkdir(join(dir, ".kiro", "agents"), { recursive: true });
        await writeFile(
            join(dir, ".kiro", "agents", "react-dev.json"),
            JSON.stringify({ name: "react-dev", description: "React", prompt: "Write React." }),
        );
        gone = [];
        changed = [];
        host = testHost({
            name: "agent-profiles",
            cwd: dir,
            dataDir: dir,
            onSessionGone: (listener) => {
                gone.push(listener);
            },
            notifySessionChanged: (session) => {
                changed.push(session);
            },
        });
    });

    afterEach(async () => {
        process.env["HOME"] = previousHome;
        await rm(dir, { recursive: true, force: true });
    });

    void it("adds the picked profile to that session only, and drops it with the session", async () => {
        const extension = await agentProfiles(host);
        const act = actions(host);
        const session = { id: 7, cwd: dir };

        assert.equal(await render(extension, 7, dir), undefined);

        const listing = await act["select"]?.({ args: { id: "kiro:react-dev" }, session });

        assert.deepEqual(listing, {
            active: "kiro:react-dev",
            profiles: [
                {
                    id: "kiro:react-dev",
                    name: "react-dev",
                    description: "React",
                    source: "Kiro agents",
                },
            ],
        });
        assert.deepEqual(changed, [7]);
        assert.match(
            String(await render(extension, 7, dir)),
            /"react-dev" agent profile[\s\S]*Write React\./,
        );
        assert.equal(await render(extension, 8, dir), undefined);

        // A new version reads the saved choice.
        assert.match(String(await render(await agentProfiles(host), 7, dir)), /Write React\./);

        for (const listener of gone) {
            await listener(7);
        }

        assert.equal(await render(extension, 7, dir), undefined);
    });

    void it("refuses a profile it cannot find, and a session-less pick", async () => {
        await agentProfiles(host);
        const act = actions(host);

        await assert.rejects(
            async () =>
                await act["select"]?.({ args: { id: "kiro:nope" }, session: { id: 1, cwd: dir } }),
            ActionError,
        );
        await assert.rejects(
            async () => await act["select"]?.({ args: { id: null }, session: null }),
            ActionError,
        );
    });

    void it("lists and renders nothing from a source that is off", async () => {
        const extension = await agentProfiles(host);
        const act = actions(host);
        const session = { id: 3, cwd: dir };

        await act["select"]?.({ args: { id: "kiro:react-dev" }, session });

        const sources = await act["setSource"]?.({
            args: { name: "kiro", on: false },
            session: null,
        });

        assert.deepEqual(sources, [
            {
                name: "kiro",
                title: "Kiro agents",
                description: "From ~/.kiro/agents and the project's .kiro/agents.",
                on: false,
            },
        ]);
        assert.deepEqual(await act["list"]?.({ args: undefined, session }), {
            active: "kiro:react-dev",
            profiles: [],
        });
        assert.equal(await render(extension, 3, dir), undefined);
    });
});
