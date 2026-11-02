import { actionRef } from "../../shared/extension-api.ts";

/** A lesson the agent proposed while the owner was working; it waits as a card until it is started or skipped. */
export type Suggestion = { id: string; slug: string; topic: string; subtopic: string };

export type LessonFile = { file: string; title: string };

/** The lessons of a session's workspace; `slug` is null when the session is not a lesson session. */
export type LessonList = { slug: string | null; lessons: LessonFile[] };

/** What starting a lesson hands to the browser: the folder of the new session and its first message. */
export type StartedLesson = { cwd: string; prompt: string };

/** The `type` of the message a lesson page posts to its parent when a quiz is submitted. */
export const QUIZ_MESSAGE = "learning.quiz";

/** The `type` of the message a lesson page posts when the reader follows a link to another lesson. */
export const OPEN_MESSAGE = "learning.open";

/** A workspace is a folder named in kebab case: `^[a-z0-9]+(-[a-z0-9]+)*$`. */
export const SLUG = /^[a-z0-9]+(-[a-z0-9]+)*$/;

export function isSlug(value: unknown): value is string {
    return typeof value === "string" && value.length <= 64 && SLUG.test(value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function parseSuggestion(value: unknown): Suggestion {
    if (!isRecord(value)) {
        throw new Error("a suggestion must be an object");
    }

    const { id, slug, topic, subtopic } = value;

    if (
        typeof id !== "string" ||
        typeof slug !== "string" ||
        typeof topic !== "string" ||
        typeof subtopic !== "string"
    ) {
        throw new Error("a suggestion needs a string id, slug, topic and subtopic");
    }

    return { id, slug, topic, subtopic };
}

function parseSuggestions(value: unknown): { suggestions: Suggestion[] } {
    if (!isRecord(value) || !Array.isArray(value["suggestions"])) {
        throw new Error("suggestions must be an object with an array");
    }

    return { suggestions: value["suggestions"].map(parseSuggestion) };
}

function parseOk(value: unknown): { ok: true } {
    if (!isRecord(value) || value["ok"] !== true) {
        throw new Error("the answer must be { ok: true }");
    }

    return { ok: true };
}

function parseStarted(value: unknown): StartedLesson {
    if (
        !isRecord(value) ||
        typeof value["cwd"] !== "string" ||
        typeof value["prompt"] !== "string"
    ) {
        throw new Error("a started lesson needs a string cwd and prompt");
    }

    return { cwd: value["cwd"], prompt: value["prompt"] };
}

function parseLessonFile(value: unknown): LessonFile {
    if (
        !isRecord(value) ||
        typeof value["file"] !== "string" ||
        typeof value["title"] !== "string"
    ) {
        throw new Error("a lesson needs a string file and title");
    }

    return { file: value["file"], title: value["title"] };
}

function parseLessons(value: unknown): LessonList {
    if (!isRecord(value) || !Array.isArray(value["lessons"])) {
        throw new Error("lessons must be an object with an array");
    }

    const slug = value["slug"];

    if (slug !== null && typeof slug !== "string") {
        throw new Error("slug must be a string or null");
    }

    return { slug, lessons: value["lessons"].map(parseLessonFile) };
}

/** The cards waiting in this session. */
export const suggestions = actionRef<undefined, { suggestions: Suggestion[] }>(
    "learning",
    "suggestions",
    parseSuggestions,
);

/** Drops a card without teaching it. */
export const skip = actionRef<{ id: string }, { ok: true }>("learning", "skip", parseOk);

/** Creates the workspace, drops the card, and returns where to open the lesson session and what to say first. */
export const start = actionRef<{ id: string }, StartedLesson>("learning", "start", parseStarted);

/** The `lessons/*.html` of this session's workspace, sorted by file. */
export const lessons = actionRef<undefined, LessonList>("learning", "lessons", parseLessons);
