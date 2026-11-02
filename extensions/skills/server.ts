/**
 * Which skills the agent is told about, and how. Each skill is `manual` (only `/skill:name`), `auto`
 * (listed with its description; the model decides) or `always` (its whole body is in the system
 * prompt). The choices live in `skills.json` in the data folder and are read on every prompt build, so
 * a change in Settings applies to the next request. `/skill:name` works for every skill in every mode.
 * Top-level sessions only: a subagent gets exactly the skills its profile names, preloaded in full.
 */
import { homedir } from "node:os";
import { isAbsolute, relative, resolve, sep } from "node:path";

import { formatSkillsForPrompt } from "@earendil-works/pi-coding-agent";
import { defineExtension, section } from "@earendil-works/pi-durable";

import {
    type Action,
    ActionError,
    type Host,
    type ResourceDiagnostic,
    type Skill,
    loadSkillsFor,
    skillBlock,
} from "../../server/sdk.ts";
import type { SkillMode, SkillProblem, SkillRow, SkillSource, SkillsView } from "./refs.ts";
import { type Modes, readModes, writeMode } from "./settings.ts";

export const meta = {
    title: "Skills",
    description:
        "Chooses how each skill is offered to the agent: not at all, listed for the model to pick, or always in the system prompt.",
};

function defaultModeOf(skill: Skill): SkillMode {
    return skill.disableModelInvocation ? "manual" : "auto";
}

function modeOf(skill: Skill, modes: Modes): SkillMode {
    return modes[skill.name] ?? defaultModeOf(skill);
}

function within(root: string, file: string): boolean {
    const path = relative(resolve(root), resolve(file));

    return path !== ".." && !path.startsWith(`..${sep}`) && !isAbsolute(path);
}

/**
 * Pi marks a skill from `~/.pi/agent/skills` as `user` and one from `<cwd>/.pi/skills` as `project`;
 * the two `.agents/skills` folders it is given as paths and calls `temporary`, so those are told apart
 * by where the file is: under the session's folder is `project`, under home is `user`, else `path`.
 */
function sourceOf(skill: Skill, cwd: string): SkillSource {
    const { scope } = skill.sourceInfo;

    if (scope === "user" || scope === "project") {
        return scope;
    }

    if (within(cwd, skill.filePath)) {
        return "project";
    }

    return within(homedir(), skill.filePath) ? "user" : "path";
}

function problemOf(diagnostic: ResourceDiagnostic): SkillProblem {
    const { collision } = diagnostic;
    const kind = diagnostic.type === "collision" ? "collision" : "warning";

    if (collision !== undefined) {
        return {
            kind,
            message: `${diagnostic.message}: ${collision.winnerPath} is used, ${collision.loserPath} is hidden`,
            path: collision.loserPath,
        };
    }

    return diagnostic.path === undefined
        ? { kind, message: diagnostic.message }
        : { kind, message: diagnostic.message, path: diagnostic.path };
}

async function viewFor(host: Host, cwd: string): Promise<SkillsView> {
    const { skills, diagnostics } = loadSkillsFor(cwd);
    const modes = await readModes(host.dataDir);
    const rows: SkillRow[] = skills.map((skill) => ({
        name: skill.name,
        description: skill.description,
        mode: modeOf(skill, modes),
        defaultMode: defaultModeOf(skill),
        source: sourceOf(skill, cwd),
        filePath: skill.filePath,
        baseDir: skill.baseDir,
    }));

    rows.sort((a, b) => a.name.localeCompare(b.name));

    return { skills: rows, problems: diagnostics.map(problemOf) };
}

export default function skillsExtension(host: Host) {
    return defineExtension({
        name: host.name,
        sections: [
            section(
                "skills",
                async (input) => {
                    // A subagent's conversation has an owner; it gets the skills its profile names, not this list.
                    if ((await host.sessionOwner(Number(input.conversationId))) !== undefined) {
                        return undefined;
                    }

                    const names = new Set((input.agent.tools ?? []).map((tool) => tool.name));
                    // A skill is loaded by reading its file: without a tool that can, offer none.
                    const reader = (["read", "bash"] as const).find((name) => names.has(name));

                    if (!reader) {
                        return undefined;
                    }

                    const { skills } = loadSkillsFor(input.agent.cwd ?? host.cwd);
                    const modes = await readModes(host.dataDir);
                    const auto = skills
                        .filter((skill) => modeOf(skill, modes) === "auto")
                        .map((skill) => ({ ...skill, disableModelInvocation: false }));
                    const always = skills
                        .filter((skill) => modeOf(skill, modes) === "always")
                        .map(skillBlock)
                        .filter((block) => block !== undefined);

                    return (
                        [formatSkillsForPrompt(auto, reader).trim(), ...always]
                            .filter((part) => part !== "")
                            .join("\n\n") || undefined
                    );
                },
                { tag: false },
            ),
        ],
    });
}

export const actions = (host: Host): Record<string, Action> => ({
    list: ({ session }) => viewFor(host, session?.cwd ?? host.cwd),
    setMode: async ({ args, session }) => {
        const cwd = session?.cwd ?? host.cwd;
        const name: unknown =
            typeof args === "object" && args !== null ? Reflect.get(args, "name") : undefined;
        const mode: unknown =
            typeof args === "object" && args !== null ? Reflect.get(args, "mode") : undefined;
        const skill = loadSkillsFor(cwd).skills.find((each) => each.name === name);

        try {
            await writeMode(
                host.dataDir,
                name,
                mode,
                skill === undefined ? undefined : defaultModeOf(skill),
            );
        } catch (error) {
            throw new ActionError(error instanceof Error ? error.message : "invalid mode");
        }

        return viewFor(host, cwd);
    },
});
