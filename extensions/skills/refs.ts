import { actionRef } from "../../shared/extension-api.ts";

/** `manual`: only with `/skill:name`. `auto`: listed in the prompt, the model decides. `always`: the whole body is in the prompt. */
export type SkillMode = "manual" | "auto" | "always";

export const MODES: readonly SkillMode[] = ["manual", "auto", "always"];

export type SkillSource = "user" | "project" | "path";

export type SkillRow = {
    name: string;
    description: string;
    mode: SkillMode;
    /** What the skill is when the owner has not chosen: `manual` if its frontmatter says `disable-model-invocation: true`, else `auto`. */
    defaultMode: SkillMode;
    source: SkillSource;
    filePath: string;
    baseDir: string;
};

export type SkillProblem = {
    kind: "warning" | "collision";
    message: string;
    path?: string;
};

export type SkillsView = {
    skills: SkillRow[];
    problems: SkillProblem[];
};

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

export function isMode(value: unknown): value is SkillMode {
    return value === "manual" || value === "auto" || value === "always";
}

function text(record: Record<string, unknown>, key: string, where: string): string {
    const value = record[key];

    if (typeof value !== "string") {
        throw new Error(`${where}.${key} must be a string`);
    }

    return value;
}

function mode(record: Record<string, unknown>, key: string, where: string): SkillMode {
    const value = record[key];

    if (!isMode(value)) {
        throw new Error(`${where}.${key} must be manual, auto or always`);
    }

    return value;
}

export function parseRow(value: unknown, where: string): SkillRow {
    if (!isRecord(value)) {
        throw new Error(`${where} must be an object`);
    }

    const source = value["source"];

    if (source !== "user" && source !== "project" && source !== "path") {
        throw new Error(`${where}.source must be user, project or path`);
    }

    return {
        name: text(value, "name", where),
        description: text(value, "description", where),
        mode: mode(value, "mode", where),
        defaultMode: mode(value, "defaultMode", where),
        source,
        filePath: text(value, "filePath", where),
        baseDir: text(value, "baseDir", where),
    };
}

export function parseProblem(value: unknown, where: string): SkillProblem {
    if (!isRecord(value)) {
        throw new Error(`${where} must be an object`);
    }

    const kind = value["kind"];
    const path = value["path"];

    if (kind !== "warning" && kind !== "collision") {
        throw new Error(`${where}.kind must be warning or collision`);
    }

    if (path !== undefined && typeof path !== "string") {
        throw new Error(`${where}.path must be a string`);
    }

    const message = text(value, "message", where);

    return path === undefined ? { kind, message } : { kind, message, path };
}

/** Checks every field and returns a clean copy. Throws a message that names the first field that is wrong. */
export function parseView(value: unknown): SkillsView {
    if (!isRecord(value)) {
        throw new Error("the skills view must be an object");
    }

    const skills = value["skills"];
    const problems = value["problems"];

    if (!Array.isArray(skills)) {
        throw new Error("skills must be an array");
    }

    if (!Array.isArray(problems)) {
        throw new Error("problems must be an array");
    }

    return {
        skills: skills.map((each: unknown, index) => parseRow(each, `skills[${String(index)}]`)),
        problems: problems.map((each: unknown, index) =>
            parseProblem(each, `problems[${String(index)}]`),
        ),
    };
}

/** Every skill the session can use, with its mode, and what Pi said about loading them. Called from a session, else the app's folder. */
export const list = actionRef<undefined, SkillsView>("skills", "list", parseView);

/** Sets how one skill is offered; the answer is the list again. */
export const setMode = actionRef<{ name: string; mode: SkillMode }, SkillsView>(
    "skills",
    "setMode",
    parseView,
);
