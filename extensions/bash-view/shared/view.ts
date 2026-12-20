/**
 * What every client draws of a `bash` call's command, worked out in one place: web draws it from here, and the native
 * client asks the server half's `view` action for the same answer. A client only maps names to its own icons and
 * colours.
 */
import { bare, JOINS, program, redirectLabel } from "./describe.ts";
import { embedded, type Embedded } from "./embedded.ts";
import { layout, split, type Part } from "./layout.ts";

/** A theme role, `command-<tone>` or `danger` or `faint`, and a Lucide icon's name. */
export type Look = { icon: string; tone: string };

/** One kind of program: every name in it wears the kind's colour and icon. */
function kind(tone: string, icons: Readonly<Record<string, string>>): Record<string, Look> {
    return Object.fromEntries(Object.entries(icons).map(([name, icon]) => [name, { icon, tone }]));
}

/** What kind of program a row runs; one not listed wears the terminal. */
const LOOKS: Readonly<Record<string, Look>> = {
    ...kind("command-git", { git: "git-branch", gh: "git-branch" }),
    ...kind("command-package", {
        pnpm: "package",
        npm: "package",
        npx: "package",
        yarn: "package",
        bun: "package",
    }),
    ...kind("command-run", { node: "play", python: "play", python3: "play", docker: "container" }),
    ...kind("command-files", {
        cd: "folder-open",
        ls: "folder",
        tree: "folder",
        mkdir: "folder-plus",
        touch: "file-plus",
        cp: "copy",
        mv: "move-right",
    }),
    ...kind("command-read", {
        cat: "file-text",
        head: "file-text",
        tail: "file-text",
        less: "file-text",
        sed: "file-text",
        awk: "file-text",
        wc: "file-text",
        jq: "braces",
    }),
    ...kind("command-search", { grep: "search", rg: "search", find: "search", fd: "search" }),
    ...kind("command-network", { curl: "globe", wget: "globe" }),
    ...kind("danger", { rm: "trash-2", rmdir: "trash-2" }),
    ...kind("faint", {
        echo: "message-square",
        printf: "message-square",
        sleep: "timer",
        exit: "log-out",
    }),
};

const PLAIN: Look = { icon: "terminal", tone: "faint" };
const ASSIGNMENT: Look = { icon: "equal", tone: "faint" };

/** One row of the panels; a blank line between statements draws nothing, so it is not a row. */
export type PanelRow =
    | { kind: "comment"; text: string }
    | { kind: "code"; text: string; embedded: Embedded[] }
    | {
          kind: "command";
          /** The command without its redirects, which are `redirects`. */
          text: string;
          embedded: Embedded[];
          depth: number;
          look: Look;
          redirects: string[];
          /** What joins it to the next row, in words, and how deep that line sits. */
          join: { words: string; depth: number } | null;
      };

export type CommandView = {
    /** One statement per line, and every long chain one part per line; the source when it does not parse. */
    formatted: string;
    /** The interpreter code in the command as written and as laid out, which a client highlights in its language. */
    embedded: { raw: Embedded[]; formatted: Embedded[] };
    /** Null when the command does not parse: a client shows it as written. */
    panels: PanelRow[] | null;
};

/** The panels of laid-out `parts`: a row per command, comment and multi-line statement. */
export function panelRows(source: string, parts: readonly Part[]): PanelRow[] {
    return parts.flatMap((part, index): PanelRow[] => {
        if (part.kind === "blank") {
            return [];
        }

        if (part.kind === "comment") {
            return [part];
        }

        if (part.kind === "code") {
            return [{ kind: "code", text: part.text, embedded: embedded(part.text) }];
        }

        const name = part.head === undefined ? undefined : program(part.head);
        const assignment = part.command !== undefined && part.command.name === undefined;
        const look = assignment
            ? ASSIGNMENT
            : ((name === undefined ? undefined : LOOKS[name]) ?? PLAIN);
        const next = parts[index + 1];
        const text = bare(source, part.pos, part.end, part.command);

        return [
            {
                kind: "command",
                text,
                embedded: embedded(text),
                depth: part.depth,
                look,
                redirects: (part.command?.redirects ?? []).map((redirect) =>
                    redirectLabel(source, redirect),
                ),
                join:
                    part.operator === undefined
                        ? null
                        : {
                              words: JOINS[part.operator] ?? part.operator,
                              depth: next?.kind === "command" ? next.depth : part.depth,
                          },
            },
        ];
    });
}

export function commandView(command: string): CommandView {
    const parts = split(command);
    const formatted = layout(command);

    return {
        formatted,
        embedded: { raw: embedded(command), formatted: embedded(formatted) },
        panels: parts === undefined ? null : panelRows(command, parts),
    };
}
