/**
 * Pi's skills for a session's folder. The prompt lists them for the agent; the browser lists them behind `/`; a message
 * that starts with `/skill:name` carries the skill's instructions. The first skill of a name wins, in this order:
 * `~/.pi/agent/skills`, `<cwd>/.pi/skills`, `<cwd>/.agents/skills`, `<cwd>/.kiro/skills`, `~/.agents/skills`. Kiro's
 * project folder holds the same `SKILL.md`, so a project that keeps its skills there needs no copy.
 */

import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

import { getAgentDir, loadSkills, stripFrontmatter } from "@earendil-works/pi-coding-agent";
import type { ResourceDiagnostic, Skill } from "@earendil-works/pi-coding-agent";

/** The skills of a folder and what Pi said about loading them, in the search order above. */
export function loadSkillsFor(cwd: string): { skills: Skill[]; diagnostics: ResourceDiagnostic[] } {
    return loadSkills({
        cwd,
        agentDir: getAgentDir(),
        // Optional places: one that is missing is no news, so Pi is not told about it and does not warn.
        skillPaths: [
            join(cwd, ".agents", "skills"),
            join(cwd, ".kiro", "skills"),
            join(homedir(), ".agents", "skills"),
        ].filter((path) => existsSync(path)),
        includeDefaults: true,
    });
}

export function skillsFor(cwd: string): Skill[] {
    return loadSkillsFor(cwd).skills;
}

/** The skill's body in a `<skill>` block, as Pi writes it; undefined when its file cannot be read. */
export function skillBlock(skill: Skill): string | undefined {
    // Pi upstream: @earendil-works/pi-coding-agent@1.4.0 src/core/agent-session.ts _expandSkillCommand: copied block format.
    let body: string;

    try {
        body = stripFrontmatter(readFileSync(skill.filePath, "utf8")).trim();
    } catch {
        return undefined;
    }

    return `<skill name="${skill.name}" location="${skill.filePath}">\nReferences are relative to ${skill.baseDir}.\n\n${body}\n</skill>`;
}

/**
 * `/skill:name request` as Pi's AgentSession expands it: the skill's body in a `<skill>` block, then the request.
 * Text that is not such a command, or names an unknown skill, comes back as it was.
 */
export function expandSkillCommand(text: string, skills: readonly Skill[]): string {
    const match = /^\/skill:(\S+)(?:\s+([\s\S]*))?$/.exec(text.trim());
    const skill = match === null ? undefined : skills.find((each) => each.name === match[1]);
    const block = skill === undefined ? undefined : skillBlock(skill);

    if (match === null || block === undefined) {
        return text;
    }

    const request = match[2]?.trim();

    return request === undefined || request === "" ? block : `${block}\n\n${request}`;
}
