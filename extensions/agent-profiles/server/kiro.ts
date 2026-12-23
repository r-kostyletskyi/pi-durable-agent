/**
 * Kiro CLI custom agents as installed: `~/.kiro/agents/`, then the nearest `.kiro/agents/` above the
 * folder, whose agents replace global ones of the same name. An agent is a `.json` file or Markdown
 * with frontmatter; its `prompt` and `file://` resources become the instructions, its `skill://`
 * resources a skill list. Tools, permissions, model and MCP servers are Kiro's own and are ignored.
 */

import { glob, readdir, readFile, stat } from "node:fs/promises";
import { homedir } from "node:os";
import { basename, dirname, extname, isAbsolute, join } from "node:path";

import {
    formatSkillsForPrompt,
    parseFrontmatter,
    type Skill,
} from "@earendil-works/pi-coding-agent";

import { recordOf } from "../../../shared/guards.ts";
import type { Profile, ProfileSource } from "./sources.ts";

type Spec = {
    file: string;
    name: string;
    description: string;
    prompt: string | undefined;
    resources: string[];
};

function text(value: unknown): string | undefined {
    return typeof value === "string" && value.trim() !== "" ? value.trim() : undefined;
}

function specOf(file: string, fields: Record<string, unknown>, body?: string): Spec {
    const resources = fields["resources"];

    return {
        file,
        name: text(fields["name"]) ?? basename(file, extname(file)),
        description: text(fields["description"]) ?? "",
        prompt: text(body) ?? text(fields["prompt"]),
        resources: Array.isArray(resources)
            ? resources.filter((each): each is string => typeof each === "string")
            : [],
    };
}

async function parse(file: string): Promise<Spec | undefined> {
    const raw = await readFile(file, "utf8");

    if (file.endsWith(".md")) {
        const { frontmatter, body } = parseFrontmatter(raw);

        // Markdown without frontmatter is a prompt file a JSON agent points at, such as dotnet-dev.md.
        return Object.keys(frontmatter).length === 0 ? undefined : specOf(file, frontmatter, body);
    }

    const fields = recordOf(JSON.parse(raw));

    return fields === undefined ? undefined : specOf(file, fields);
}

async function readFolder(folder: string): Promise<Spec[]> {
    const names = await readdir(folder).catch(() => []);
    const specs: Spec[] = [];

    for (const name of names.filter((each) => /\.(json|md)$/.test(each)).toSorted()) {
        try {
            const spec = await parse(join(folder, name));

            if (spec !== undefined) {
                specs.push(spec);
            }
        } catch {
            // A file that does not parse is not an agent; the others still are.
        }
    }

    return specs;
}

async function projectFolder(cwd: string): Promise<string | undefined> {
    for (let folder = cwd; ; folder = dirname(folder)) {
        const candidate = join(folder, ".kiro", "agents");

        if ((await stat(candidate).catch(() => undefined))?.isDirectory() === true) {
            return candidate;
        }

        if (dirname(folder) === folder) {
            return undefined;
        }
    }
}

/**
 * The files a `file://` or `skill://` URI names, sorted. Kiro V3 resolves a relative path from the
 * agent's folder; older installs wrote it from the folder that holds `.kiro`, or from the workspace,
 * so all three are tried in that order.
 */
async function matches(uri: string, agentFile: string, cwd: string): Promise<string[]> {
    const path = uri.replace(/^[a-z]+:\/\//, "");
    const pattern = path.startsWith("~/") ? join(homedir(), path.slice(2)) : path;
    const folder = dirname(agentFile);
    const bases = isAbsolute(pattern) ? [folder] : [folder, dirname(dirname(folder)), cwd];

    for (const base of bases) {
        const found: string[] = [];

        for await (const each of glob(pattern, { cwd: base })) {
            found.push(each);
        }

        if (found.length > 0) {
            return found.map((each) => (isAbsolute(each) ? each : join(base, each))).toSorted();
        }
    }

    return [];
}

async function skillOf(file: string): Promise<Skill | undefined> {
    const { frontmatter } = parseFrontmatter(await readFile(file, "utf8"));
    const name = text(frontmatter["name"]) ?? basename(dirname(file));
    const description = text(frontmatter["description"]);

    return description === undefined
        ? undefined
        : {
              name,
              description,
              filePath: file,
              baseDir: dirname(file),
              sourceInfo: { path: file, source: "kiro", scope: "user", origin: "top-level" },
              disableModelInvocation: false,
          };
}

async function instructions(spec: Spec, cwd: string): Promise<string> {
    const parts: string[] = [];

    if (spec.prompt?.startsWith("file://") === true) {
        const [found] = await matches(spec.prompt, spec.file, cwd);

        if (found === undefined) {
            throw new Error(`${spec.name}: prompt file not found: ${spec.prompt}`);
        }

        parts.push((await readFile(found, "utf8")).trim());
    } else if (spec.prompt !== undefined) {
        parts.push(spec.prompt);
    }

    const files = new Set<string>();
    const skills: Skill[] = [];

    for (const uri of spec.resources) {
        for (const file of await matches(uri, spec.file, cwd)) {
            if (uri.startsWith("skill://")) {
                const skill = await skillOf(file).catch(() => undefined);

                if (skill !== undefined && !skills.some((each) => each.filePath === file)) {
                    skills.push(skill);
                }
            } else if (uri.startsWith("file://")) {
                files.add(file);
            }
        }
    }

    for (const file of files) {
        // A resource that cannot be read is left out, as Kiro does with a glob that matches nothing.
        const body = await readFile(file, "utf8").catch(() => undefined);

        if (body !== undefined) {
            parts.push(`<resource path="${file}">\n${body.trim()}\n</resource>`);
        }
    }

    if (skills.length > 0) {
        parts.push(formatSkillsForPrompt(skills, "read").trim());
    }

    return parts.filter((part) => part !== "").join("\n\n");
}

export const kiro: ProfileSource = {
    name: "kiro",
    title: "Kiro agents",
    description: "From ~/.kiro/agents and the project's .kiro/agents.",
    async list(cwd) {
        const global = join(homedir(), ".kiro", "agents");
        const project = await projectFolder(cwd);
        const profiles = new Map<string, Profile>();

        for (const folder of project === undefined || project === global
            ? [global]
            : [global, project]) {
            for (const spec of await readFolder(folder)) {
                profiles.set(spec.name, {
                    name: spec.name,
                    description: spec.description,
                    instructions: () => instructions(spec, cwd),
                });
            }
        }

        return [...profiles.values()];
    },
};
