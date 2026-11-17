/**
 * Raw HTTP under `/api/extensions/learning/http`: the quiz widget, and the files of a workspace. GET
 * only. The lesson is shown in a sandboxed iframe, and every file also carries a sandbox policy of
 * its own, so opening one directly gives its scripts no access to the app.
 *
 * A sandboxed frame without same-origin has an opaque origin, so everything it loads on its own is
 * a cross-site request and the core refuses it. A lesson page is therefore sent self-contained: the
 * quiz widget, the stylesheets and scripts of its workspace, and its images are written into it.
 */
import { readFile, realpath, stat } from "node:fs/promises";
import type { ServerResponse } from "node:http";
import { isAbsolute, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";

import type { HttpHandler } from "../../../server/sdk.ts";
import { isSlug } from "../refs.ts";
import { workspaceDir } from "./workspace.ts";

const TYPES: Record<string, string> = {
    ".html": "text/html; charset=utf-8",
    ".css": "text/css; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
    ".json": "application/json; charset=utf-8",
    ".svg": "image/svg+xml",
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".gif": "image/gif",
    ".webp": "image/webp",
    ".woff": "font/woff",
    ".woff2": "font/woff2",
    ".txt": "text/plain; charset=utf-8",
};

const IMAGES: Record<string, string> = {
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".gif": "image/gif",
    ".webp": "image/webp",
    ".svg": "image/svg+xml",
};

/** How a lesson names the quiz widget, with or without an origin in front. */
const QUIZ_SRC = /\/api\/extensions\/learning\/http\/quiz\.js(?:[?#].*)?$/;

const QUIZ = fileURLToPath(new URL("../assets/quiz.js", import.meta.url));

function send(response: ServerResponse, status: number, type: string, body: string | Buffer): void {
    response.writeHead(status, {
        "content-type": type,
        "content-length": Buffer.byteLength(body),
        "cache-control": "no-store",
        "x-content-type-options": "nosniff",
        "content-security-policy": "sandbox allow-scripts",
    });
    response.end(body);
}

function notFound(response: ServerResponse): void {
    send(response, 404, "text/plain; charset=utf-8", "Not found");
}

/** The decoded segments of a path under a workspace, or undefined for anything that could leave it. */
function segmentsOf(rest: string): string[] | undefined {
    const segments: string[] = [];

    for (const raw of rest.split("/")) {
        let segment: string;

        try {
            segment = decodeURIComponent(raw);
        } catch {
            return undefined;
        }

        if (segment === "" || segment === "." || segment === ".." || /[/\\\0]/.test(segment)) {
            return undefined;
        }

        segments.push(segment);
    }

    return segments;
}

function inside(root: string, path: string): boolean {
    const found = relative(root, path);

    return found !== "" && found !== ".." && !found.startsWith(`..${sep}`) && !isAbsolute(found);
}

/** The file under the workspace that the segments name, after symlinks; undefined if it is not one inside it. */
async function resolveFile(slug: string, segments: string[]): Promise<string | undefined> {
    try {
        const root = await realpath(workspaceDir(slug));
        const real = await realpath(join(root, ...segments));

        if (!inside(root, real) || !(await stat(real)).isFile()) {
            return undefined;
        }

        return real;
    } catch {
        return undefined;
    }
}

/**
 * The segments a reference names from a page in `base` (its folder, relative to the workspace), or
 * undefined when it is not a plain relative path or leaves the workspace.
 */
function localRef(ref: string, base: readonly string[]): string[] | undefined {
    if (
        ref === "" ||
        ref.startsWith("#") ||
        ref.startsWith("/") ||
        /^[a-z][a-z0-9+.-]*:/i.test(ref)
    ) {
        return undefined;
    }

    const found = [...base];

    for (const raw of (ref.split(/[?#]/)[0] ?? "").split("/")) {
        let part: string;

        try {
            part = decodeURIComponent(raw);
        } catch {
            return undefined;
        }

        if (/[/\\\0]/.test(part)) {
            return undefined;
        }

        if (part === ".." && found.length === 0) {
            return undefined;
        }

        if (part === "..") {
            found.pop();
        } else if (part !== "" && part !== ".") {
            found.push(part);
        }
    }

    return found.length > 0 ? found : undefined;
}

/** One attribute of a start tag: its value, and the text to cut to remove it. */
function attribute(tag: string, name: string): { value: string; text: string } | undefined {
    const found = new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s"'>]+))`, "i").exec(
        tag,
    );

    return found === null
        ? undefined
        : { value: found[1] ?? found[2] ?? found[3] ?? "", text: found[0] };
}

async function replaceAsync(
    text: string,
    pattern: RegExp,
    replace: (match: RegExpExecArray) => Promise<string | undefined>,
): Promise<string> {
    const parts: string[] = [];
    let last = 0;

    for (const match of text.matchAll(pattern)) {
        parts.push(text.slice(last, match.index), (await replace(match)) ?? match[0]);
        last = match.index + match[0].length;
    }

    parts.push(text.slice(last));

    return parts.join("");
}

async function readText(slug: string, segments: string[] | undefined, extensions: string[]) {
    const last = segments?.at(-1);

    if (segments === undefined || last === undefined || !extensions.includes(extensionOf(last))) {
        return undefined;
    }

    const file = await resolveFile(slug, segments);

    return file === undefined ? undefined : { file, text: await readFile(file, "utf8") };
}

/** Text that sits inside `<script>` or `<style>` must not be able to close it. */
const inScript = (code: string) => code.replace(/<\/(script)/gi, "<\\/$1");
const inStyle = (css: string) => css.replace(/<\/(style)/gi, "<\\/$1");

/**
 * The page with the quiz widget, the workspace's stylesheets and scripts, and its images written
 * into it. A reference that is absolute, missing, or outside the workspace stays as it was.
 */
async function selfContained(html: string, slug: string, page: string[]): Promise<string> {
    const base = page.slice(0, -1);
    const scripts = await replaceAsync(
        html,
        /<script\b([^>]*)>\s*<\/script\s*>/gi,
        async (match) => {
            const attrs = match[1] ?? "";
            const src = attribute(attrs, "src");

            if (src === undefined) {
                return undefined;
            }

            const code = QUIZ_SRC.test(src.value)
                ? await readFile(QUIZ, "utf8")
                : (await readText(slug, localRef(src.value, base), [".js", ".mjs"]))?.text;

            return code === undefined
                ? undefined
                : `<script${attrs.replace(src.text, "")}>${inScript(code)}</script>`;
        },
    );
    const styled = await replaceAsync(scripts, /<link\b[^>]*>/gi, async (match) => {
        const rel = attribute(match[0], "rel")?.value.toLowerCase().split(/\s+/);
        const href = attribute(match[0], "href");

        if (href === undefined || !rel?.includes("stylesheet")) {
            return undefined;
        }

        const css = await readText(slug, localRef(href.value, base), [".css"]);

        return css === undefined ? undefined : `<style>${inStyle(css.text)}</style>`;
    });

    return await replaceAsync(styled, /<img\b[^>]*>/gi, async (match) => {
        const src = attribute(match[0], "src");
        const segments = src === undefined ? undefined : localRef(src.value, base);
        const type = IMAGES[extensionOf(segments?.at(-1) ?? "")];
        const file =
            segments === undefined || type === undefined
                ? undefined
                : await resolveFile(slug, segments);

        if (src === undefined || file === undefined || type === undefined) {
            return undefined;
        }

        const data = (await readFile(file)).toString("base64");

        return match[0].replace(src.text, ` src="data:${type};base64,${data}"`);
    });
}

function extensionOf(name: string): string {
    const dot = name.lastIndexOf(".");

    return dot < 0 ? "" : name.slice(dot).toLowerCase();
}

export const learningHttp: HttpHandler = async ({ request, response, path }) => {
    if (request.method !== "GET") {
        response.setHeader("allow", "GET");
        send(response, 405, "text/plain; charset=utf-8", "Method not allowed");

        return;
    }

    const pathname = path.split(/[?#]/)[0] ?? "";

    if (pathname === "/quiz.js") {
        send(response, 200, TYPES[".js"] ?? "text/javascript", await readFile(QUIZ));

        return;
    }

    const match = /^\/lesson\/([^/]+)\/(.+)$/.exec(pathname);
    const slug = match?.[1];
    const segments = match?.[2] === undefined ? undefined : segmentsOf(match[2]);
    const last = segments?.at(-1);
    const type = last === undefined ? undefined : TYPES[extensionOf(last)];

    if (!isSlug(slug) || segments === undefined || type === undefined) {
        notFound(response);

        return;
    }

    const file = await resolveFile(slug, segments);

    if (file === undefined) {
        notFound(response);

        return;
    }

    if (extensionOf(last ?? "") === ".html") {
        send(
            response,
            200,
            type,
            await selfContained(await readFile(file, "utf8"), slug, segments),
        );

        return;
    }

    send(response, 200, type, await readFile(file));
};
