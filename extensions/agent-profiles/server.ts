/**
 * Agent profiles: a conversation can take another agent's instructions, picked beside Send. They add
 * to the system prompt as one section; the model, tools and rules stay as they are.
 */

import { defineExtension, section } from "@earendil-works/pi-durable";

import { type Action, ActionError, type Host } from "../../server/sdk.ts";
import { isRecord, messageOf } from "../../shared/guards.ts";
import type { Listing, SourceInfo } from "./refs.ts";
import { type Profile, SOURCES } from "./server/sources.ts";
import { changeState, currentState, loadState } from "./server/state.ts";

export const meta = {
    title: "Agent profiles",
    description:
        "Switches a conversation to an installed agent's instructions, such as a Kiro agent.",
};

const on = () => SOURCES.filter((source) => !currentState().disabled.includes(source.name));

async function find(id: string, cwd: string): Promise<Profile | undefined> {
    const at = id.indexOf(":");
    const source = on().find((each) => each.name === id.slice(0, at));

    return (await source?.list(cwd))?.find((profile) => profile.name === id.slice(at + 1));
}

async function listing(session: number, cwd: string): Promise<Listing> {
    const profiles = await Promise.all(
        on().map(async (source) =>
            (await source.list(cwd)).map((profile) => ({
                id: `${source.name}:${profile.name}`,
                name: profile.name,
                description: profile.description,
                source: source.title,
            })),
        ),
    );

    return { active: currentState().sessions[String(session)] ?? null, profiles: profiles.flat() };
}

const sourceList = (): SourceInfo[] =>
    SOURCES.map(({ name, title, description }) => ({
        name,
        title,
        description,
        on: !currentState().disabled.includes(name),
    }));

export default async function agentProfiles(host: Host) {
    await loadState(host.dataDir);

    host.onSessionGone(async (session) => {
        if (Object.hasOwn(currentState().sessions, String(session))) {
            await changeState(host.dataDir, (state) => {
                const { [String(session)]: _gone, ...sessions } = state.sessions;

                return { ...state, sessions };
            });
        }
    });

    return defineExtension({
        name: host.name,
        sections: [
            section("agent_profile", async (input) => {
                const id = currentState().sessions[String(input.conversationId)];

                if (id === undefined) {
                    return undefined;
                }

                try {
                    const profile = await find(id, input.agent.cwd ?? host.cwd);

                    if (profile === undefined) {
                        return undefined;
                    }

                    return `The user switched this conversation to the "${profile.name}" agent profile. Its instructions below add to the rules above.\n\n${await profile.instructions()}`;
                } catch (error) {
                    // A broken profile is no section, never a failed request.
                    host.log(`${id}: ${messageOf(error)}`);

                    return undefined;
                }
            }),
        ],
    });
}

export const actions = (host: Host): Record<string, Action> => ({
    list: async ({ session }) => {
        if (session === null) {
            throw new ActionError("a session is required");
        }

        return await listing(session.id, session.cwd ?? host.cwd);
    },
    select: async ({ args, session }) => {
        const id = isRecord(args) ? args["id"] : undefined;

        if (session === null) {
            throw new ActionError("a session is required");
        }

        if (id !== null && typeof id !== "string") {
            throw new ActionError("args must be { id: string | null }");
        }

        const cwd = session.cwd ?? host.cwd;

        if (id !== null && (await find(id, cwd)) === undefined) {
            throw new ActionError(`no such profile: ${id}`);
        }

        await changeState(host.dataDir, (state) => {
            const { [String(session.id)]: _old, ...sessions } = state.sessions;

            return {
                ...state,
                sessions: id === null ? sessions : { ...sessions, [session.id]: id },
            };
        });
        host.notifySessionChanged(session.id);

        return await listing(session.id, cwd);
    },
    sources: () => sourceList(),
    setSource: async ({ args }) => {
        const name = isRecord(args) ? args["name"] : undefined;
        const enabled = isRecord(args) ? args["on"] : undefined;

        if (!SOURCES.some((source) => source.name === name) || typeof enabled !== "boolean") {
            throw new ActionError("args must be { name: <a source>, on: boolean }");
        }

        await changeState(host.dataDir, (state) => {
            const disabled = state.disabled.filter((each) => each !== name);

            return { ...state, disabled: enabled ? disabled : [...disabled, String(name)] };
        });

        return sourceList();
    },
});
