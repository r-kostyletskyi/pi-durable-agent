/** The learning root and the teaching workspaces under it, as the `teach` skill lays them out. */
import { readdir, readFile } from "node:fs/promises";
import { homedir } from "node:os";
import { isAbsolute, join, relative, resolve, sep } from "node:path";

import type { LessonFile } from "../refs.ts";
import { isSlug } from "../refs.ts";

/** At most this many learning-record titles per workspace reach the prompt; the newest are kept. */
export const RECORDS_IN_PROMPT = 50;

/** `~/learning`, or `PI_LEARNING_ROOT` when set. Read on every call, so a test can point it elsewhere. */
export function learningRoot(): string {
    const given = process.env["PI_LEARNING_ROOT"];

    return resolve(given !== undefined && given !== "" ? given : join(homedir(), "learning"));
}

/** The workspace a session works in: the first folder under the root that holds its folder, or null. */
export function slugOfCwd(cwd: string | null | undefined): string | null {
    if (cwd === null || cwd === undefined || cwd === "") {
        return null;
    }

    const path = relative(learningRoot(), resolve(cwd));

    if (path === "" || path === ".." || path.startsWith(`..${sep}`) || isAbsolute(path)) {
        return null;
    }

    const first = path.split(sep)[0];

    return isSlug(first) ? first : null;
}

export function workspaceDir(slug: string): string {
    return join(learningRoot(), slug);
}

async function names(dir: string, extension: string): Promise<string[]> {
    try {
        const entries = await readdir(dir, { withFileTypes: true });

        return entries
            .filter((entry) => !entry.isDirectory() && entry.name.endsWith(extension))
            .map((entry) => entry.name)
            .toSorted((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    } catch {
        return [];
    }
}

async function text(file: string): Promise<string | undefined> {
    try {
        return await readFile(file, "utf8");
    } catch {
        return undefined;
    }
}

const ENTITIES: Record<string, string> = {
    amp: "&",
    lt: "<",
    gt: ">",
    quot: '"',
    apos: "'",
    nbsp: " ",
};

function decode(raw: string): string {
    return raw.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, (whole, body: string) => {
        if (body.startsWith("#")) {
            const code =
                body[1]?.toLowerCase() === "x"
                    ? parseInt(body.slice(2), 16)
                    : Number(body.slice(1));

            return Number.isInteger(code) && code > 0 && code <= 0x10ffff
                ? String.fromCodePoint(code)
                : whole;
        }

        return ENTITIES[body.toLowerCase()] ?? whole;
    });
}

function clean(raw: string): string {
    return decode(raw).replace(/\s+/g, " ").trim();
}

/** The lessons of a workspace, sorted by file; the title is the page's `<title>`, else the file name. */
export async function readLessons(slug: string): Promise<LessonFile[]> {
    const dir = join(workspaceDir(slug), "lessons");
    const files = await names(dir, ".html");

    return await Promise.all(
        files.map(async (file) => {
            const html = (await text(join(dir, file))) ?? "";
            const title = clean(/<title[^>]*>([\s\S]*?)<\/title>/i.exec(html)?.[1] ?? "");

            return { file, title: title === "" ? file.replace(/\.html$/, "") : title };
        }),
    );
}

/** A Markdown file's first `#` heading, if it has one. */
function heading(markdown: string): string | undefined {
    const found = /^#{1,6}[ \t]+(.+?)[ \t#]*$/m.exec(markdown);
    const title = found?.[1] === undefined ? "" : clean(found[1]);

    return title === "" ? undefined : title;
}

export type WorkspaceSummary = {
    slug: string;
    /** The first heading of `MISSION.md`, or undefined without one. */
    mission: string | undefined;
    /** Titles of `learning-records/*.md`, oldest first: what the owner already learned here. */
    learned: string[];
};

/** Every workspace under the root, sorted by slug; a root that does not exist has none. */
export async function readWorkspaces(): Promise<WorkspaceSummary[]> {
    const root = learningRoot();
    let entries;

    try {
        entries = await readdir(root, { withFileTypes: true });
    } catch {
        return [];
    }

    const slugs = entries
        .filter((entry) => entry.isDirectory() && isSlug(entry.name))
        .map((entry) => entry.name)
        .toSorted((a, b) => (a < b ? -1 : a > b ? 1 : 0));

    return await Promise.all(
        slugs.map(async (slug) => {
            const dir = join(root, slug);
            const mission = heading((await text(join(dir, "MISSION.md"))) ?? "");
            const records = join(dir, "learning-records");
            const learned = await Promise.all(
                (await names(records, ".md")).map(async (file) => {
                    const title = heading((await text(join(records, file))) ?? "");

                    return title ?? file.replace(/^\d+-/, "").replace(/\.md$/, "");
                }),
            );

            return { slug, mission, learned };
        }),
    );
}
