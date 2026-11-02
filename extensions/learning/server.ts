/**
 * PDP learning lessons on top of the `teach` skill. While the owner works, the agent may propose a
 * lesson on a subtopic of their learning plan (`suggest_lesson`); the proposal waits as a card until
 * it is started, which opens a session in a teaching workspace under the learning root, or skipped.
 * In a lesson session the agent is told how to write a lesson whose quiz answers come back to it.
 * Top-level sessions only: a subagent gets neither the sections nor a working tool.
 */
import { randomUUID } from "node:crypto";
import { mkdir } from "node:fs/promises";

import { defineExtension, defineTool, section } from "@earendil-works/pi-durable";
import { Type } from "typebox";

import { type Action, ActionError, type Host, type HttpHandler } from "../../server/sdk.ts";
import { learningHttp } from "./http.ts";
import { lessonSection, workSection } from "./prompt.ts";
import type { LessonList, StartedLesson, Suggestion } from "./refs.ts";
import { isSlug } from "./refs.ts";
import { pending, update } from "./store.ts";
import { readLessons, readWorkspaces, slugOfCwd, workspaceDir } from "./workspace.ts";

export const meta = {
    title: "Learning lessons",
    description:
        "Turns the owner's learning plan into lessons: suggests a lesson while you work, and teaches it in its own workspace with a quiz whose answers come back to the chat.",
};

const reply = (text: string, isError = false) => ({
    output: [{ type: "text" as const, text }],
    ...(isError ? { isError } : {}),
});

/** One line, no double quotes (the first message quotes it), and not longer than a title needs to be. */
function line(value: string): string {
    return value.replace(/\s+/g, " ").replaceAll('"', "'").trim().slice(0, 200);
}

function sameLesson(a: Suggestion, slug: string, subtopic: string): boolean {
    return a.slug === slug && a.subtopic.toLowerCase() === subtopic.toLowerCase();
}

function idOf(args: unknown): string {
    const id: unknown =
        typeof args === "object" && args !== null ? Reflect.get(args, "id") : undefined;

    if (typeof id !== "string" || id === "") {
        throw new ActionError("a card id is required");
    }

    return id;
}

function sessionOf(session: Parameters<Action>[0]["session"]): number {
    if (session === null) {
        throw new ActionError("Open a session first.");
    }

    return session.id;
}

export default function learning(host: Host) {
    const suggestLesson = defineTool({
        name: "suggest_lesson",
        description:
            "Show the owner a card offering a lesson on one subtopic of their learning plan (PDP). The lesson is taught later, in its own session; this call only offers it. Use it once per subtopic, from a work session only.",
        parameters: Type.Object(
            {
                slug: Type.String({
                    description:
                        "The workspace, the PDP topic in kebab case: lowercase letters and digits joined by single hyphens. A new workspace is fine.",
                }),
                topic: Type.String({ description: "The PDP topic, as the plan words it." }),
                subtopic: Type.String({
                    description:
                        "The one narrow thing the current work touches and the lesson would teach.",
                }),
            },
            { additionalProperties: false },
        ),
        // The same slug and subtopic is never added twice, so running it again changes nothing.
        replay: "safe",
        execute: async (args, api, context) => {
            const session = Number(api.conversationId);

            if ((await host.sessionOwner(session)) !== undefined) {
                return reply("suggest_lesson is not available in a subagent.", true);
            }

            if (slugOfCwd((await api.agent(context)).cwd ?? host.cwd) !== null) {
                return reply(
                    "suggest_lesson is for work sessions. This is a lesson session: teach here.",
                    true,
                );
            }

            const slug = args.slug.trim();
            const topic = line(args.topic);
            const subtopic = line(args.subtopic);

            if (!isSlug(slug)) {
                return reply(
                    `slug must be kebab case (lowercase letters and digits joined by hyphens, at most 64 characters), got "${args.slug.slice(0, 80)}".`,
                    true,
                );
            }

            if (topic === "" || subtopic === "") {
                return reply("topic and subtopic are required.", true);
            }

            const added = await update(host.dataDir, session, (current) =>
                current.some((card) => sameLesson(card, slug, subtopic))
                    ? undefined
                    : [...current, { id: randomUUID(), slug, topic, subtopic }],
            );

            if (added === undefined) {
                return reply("That lesson card is already shown.");
            }

            host.notifySessionChanged(session);

            return reply("Lesson card shown to the user.");
        },
    });

    return defineExtension({
        name: host.name,
        tools: [suggestLesson],
        sections: [
            section("learning", async (input) => {
                // A subagent's conversation has an owner; a session a person started has none.
                if ((await host.sessionOwner(Number(input.conversationId))) !== undefined) {
                    return undefined;
                }

                const slug = slugOfCwd(input.agent.cwd ?? host.cwd);

                return slug === null ? workSection(await readWorkspaces()) : lessonSection(slug);
            }),
        ],
    });
}

export const actions = (host: Host): Record<string, Action> => ({
    async suggestions({ session }) {
        return { suggestions: await pending(host.dataDir, sessionOf(session)) };
    },
    async skip({ args, session }) {
        const id = idOf(args);
        const owner = sessionOf(session);

        await update(host.dataDir, owner, (current) =>
            current.some((card) => card.id === id)
                ? current.filter((card) => card.id !== id)
                : undefined,
        );
        host.notifySessionChanged(owner);

        return { ok: true };
    },
    async start({ args, session }): Promise<StartedLesson> {
        const id = idOf(args);
        const owner = sessionOf(session);
        const card = (await pending(host.dataDir, owner)).find((each) => each.id === id);

        if (card === undefined) {
            throw new ActionError("That lesson card is gone.");
        }

        if (!isSlug(card.slug)) {
            throw new ActionError(`"${String(card.slug)}" is not a workspace name.`);
        }

        const cwd = workspaceDir(card.slug);
        const title = await host.sessionTitle(owner);
        const context =
            title === null || title === ""
                ? "the work in the session this card came from"
                : `the work in the session "${line(title)}"`;

        await mkdir(cwd, { recursive: true });
        await update(host.dataDir, owner, (current) => current.filter((each) => each.id !== id));
        host.notifySessionChanged(owner);

        return {
            cwd,
            prompt: [
                "/skill:teach",
                `Make ONE lesson on "${card.subtopic}" (topic "${card.topic}"), linked to ${context}. Follow the quiz contract in this session's system prompt.`,
            ].join("\n"),
        };
    },
    async lessons({ session }): Promise<LessonList> {
        const slug = slugOfCwd(session?.cwd);

        return slug === null ? { slug, lessons: [] } : { slug, lessons: await readLessons(slug) };
    },
});

export const http = (): HttpHandler => learningHttp;
