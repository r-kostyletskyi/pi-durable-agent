import {
    Braces,
    Container,
    Copy,
    CornerDownRight,
    Equal,
    FilePlus,
    FileText,
    Folder,
    FolderOpen,
    FolderPlus,
    GitBranch,
    Globe,
    LogOut,
    type LucideIcon,
    MessageSquare,
    MoveRight,
    Package,
    Play,
    Search,
    Terminal,
    Timer,
    Trash2,
} from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";
import { PANE } from "@/ui/pane.tsx";

import type { PanelRow } from "../shared/view.ts";
import { CommandCode } from "./command-code.tsx";

/** The icons `shared/view.ts` names. */
const ICONS: Readonly<Record<string, LucideIcon>> = {
    "git-branch": GitBranch,
    package: Package,
    play: Play,
    container: Container,
    "folder-open": FolderOpen,
    folder: Folder,
    "folder-plus": FolderPlus,
    "file-plus": FilePlus,
    copy: Copy,
    "move-right": MoveRight,
    "file-text": FileText,
    braces: Braces,
    search: Search,
    globe: Globe,
    "trash-2": Trash2,
    "message-square": MessageSquare,
    timer: Timer,
    "log-out": LogOut,
    terminal: Terminal,
    equal: Equal,
};

/** The tones `shared/view.ts` names, written out whole so Tailwind finds them. */
const TONES: Readonly<Record<string, string>> = {
    "command-git": "text-command-git",
    "command-package": "text-command-package",
    "command-run": "text-command-run",
    "command-files": "text-command-files",
    "command-read": "text-command-read",
    "command-search": "text-command-search",
    "command-network": "text-command-network",
    danger: "text-danger",
    faint: "text-faint",
};

/** Tailwind needs whole class names; a part deeper than the last level stays at it. */
const DEPTHS = ["", "ml-5", "ml-10", "ml-15"] as const;

function depthClass(depth: number): string {
    return DEPTHS[Math.min(depth, DEPTHS.length - 1)] ?? "";
}

/**
 * A laid-out command in one frame, a row per command: the kind of program it runs as an icon, its redirects as badges,
 * and between two rows what joins them.
 */
export function Panels({ rows }: { rows: readonly PanelRow[] }) {
    return (
        <div className={cn(PANE, "bg-sunken flex min-w-0 flex-col gap-1 px-3 py-2.5")}>
            {rows.map((row, index) => {
                if (row.kind === "comment") {
                    return (
                        // oxlint-disable-next-line react/no-array-index-key -- rows of one command have no id; their order is the identity
                        <p key={index} className="text-meta text-faint font-mono">
                            {row.text}
                        </p>
                    );
                }

                if (row.kind === "code") {
                    return (
                        <pre
                            // oxlint-disable-next-line react/no-array-index-key -- likewise
                            key={index}
                            className="text-code text-ink font-mono break-all whitespace-pre-wrap"
                        >
                            <code>
                                <CommandCode command={row.text} />
                            </code>
                        </pre>
                    );
                }

                const Icon = ICONS[row.look.icon] ?? Terminal;

                return (
                    // oxlint-disable-next-line react/no-array-index-key -- likewise
                    <div key={index} className="flex min-w-0 flex-col gap-1">
                        <div
                            className={cn("flex min-w-0 items-start gap-2", depthClass(row.depth))}
                        >
                            <Icon
                                aria-hidden
                                className={cn("mt-0.5 size-3.5 shrink-0", TONES[row.look.tone])}
                            />
                            <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-1">
                                <code className="text-code text-ink font-mono break-all whitespace-pre-wrap">
                                    <CommandCode command={row.text} />
                                </code>
                                {row.redirects.map((label, at) => (
                                    // oxlint-disable-next-line react/no-array-index-key -- a command's redirects have no id; their order is the identity
                                    <Badge key={at} className="max-w-full">
                                        <span className="truncate">{label}</span>
                                    </Badge>
                                ))}
                            </div>
                        </div>
                        {row.join === null ? null : (
                            <div
                                className={cn(
                                    "text-meta text-faint flex items-center gap-1",
                                    depthClass(row.join.depth),
                                )}
                            >
                                <CornerDownRight aria-hidden className="size-3" />
                                {row.join.words}
                            </div>
                        )}
                    </div>
                );
            })}
        </div>
    );
}
