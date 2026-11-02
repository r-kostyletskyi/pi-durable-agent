import { ChevronRight, Hammer, LoaderCircle, RotateCw, X } from "lucide-react";
import { type ReactNode, useState } from "react";

import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { ScrollArea } from "@/components/ui/scroll-area";

import { type FolderSettingsSection, useSettingsSections } from "../extensions.ts";
import { rebuildShell, restartServer } from "../lib/api.ts";
import { toast } from "../lib/toast.ts";
import type { SettingsGroup, SettingsProps } from "../sdk/types.ts";
import { ItemBoundary } from "../ui/item-boundary.tsx";
import { AppearanceButton } from "./appearance-dialog.tsx";
import { ExtensionsButton } from "./extensions-dialog.tsx";

export type Props = {
    model: string;
    cwd: string;
    session: SettingsProps["session"];
    open: boolean;
    epoch: number;
    onClose: () => void;
};

export function SettingsContent({ model, cwd, session, epoch, onClose }: Omit<Props, "open">) {
    const sections = useSettingsSections();
    const [open, setOpen] = useState(readOpen);

    const toggle = (key: string, next: boolean) => {
        const updated = new Set(open);

        if (next) {
            updated.add(key);
        } else {
            updated.delete(key);
        }

        localStorage.setItem(OPEN_KEY, JSON.stringify([...updated]));
        setOpen(updated);
    };

    return (
        <div className="flex w-full min-w-0 flex-col lg:w-[360px] lg:shrink-0">
            {/* Pinned to the right edge while the panel narrows: it leaves like a drawer, not a squashed card. */}
            <header className="border-edge-soft flex items-center justify-between border-b px-3 py-2.5">
                <h2 className="text-interface text-ink font-medium">Settings</h2>
                <button
                    type="button"
                    onClick={onClose}
                    title="Close"
                    className="rounded-control text-muted hover:bg-raised flex size-6 items-center justify-center"
                >
                    <X className="size-4" />
                </button>
            </header>

            <ScrollArea className="min-h-0 flex-1">
                <div className="divide-edge-soft flex flex-col divide-y">
                    <section className="flex flex-col gap-1.5 p-3">
                        <h3 className="text-meta text-faint">Session</h3>
                        <Row label="model" value={model} />
                        <Row label="folder" value={cwd} />
                    </section>

                    {/* Nothing reads until the first open; it then stays, so the closing panel still has content. */}
                    {epoch === 0
                        ? null
                        : groupSections(sections).map(({ id, label, items }) => (
                              <section key={id} className="flex flex-col gap-1.5 pt-3">
                                  <h3 className="text-meta text-faint px-3">{label}</h3>
                                  <div className="divide-edge-soft border-edge-soft flex flex-col divide-y border-t">
                                      {items.map((item) => (
                                          <SectionRow
                                              key={`${item.folder}:${item.id}:${String(epoch)}`}
                                              item={item}
                                              session={session}
                                              open={open}
                                              onToggle={toggle}
                                          />
                                      ))}
                                  </div>
                              </section>
                          ))}
                </div>
            </ScrollArea>

            <footer className="border-edge-soft flex items-center gap-1 border-t px-3 py-2">
                <ExtensionsButton />
                <AppearanceButton />
                <RestartButton />
                <BuildButton />
            </footer>
        </div>
    );
}

const OPEN_KEY = "settings:open";

/** Group order and headings are the shell's; a section names its group, never the heading. */
const GROUPS: readonly { id: SettingsGroup; label: string }[] = [
    { id: "agent", label: "Agent" },
    { id: "device", label: "Device" },
];

type Group = { id: string; label: string; items: FolderSettingsSection[] };

/** The groups that have sections, in order; a missing or unknown `group` lands in "Other", last. */
function groupSections(sections: readonly FolderSettingsSection[]): Group[] {
    const groups: Group[] = [...GROUPS, { id: "other", label: "Other" }].map(({ id, label }) => ({
        id,
        label,
        items: [],
    }));
    const other = groups[groups.length - 1];

    for (const section of sections) {
        const into = groups.find((group) => group.id === section.group && group !== other);

        (into ?? other)?.items.push(section);
    }

    return groups.filter((group) => group.items.length > 0);
}

/** The `${folder}:${id}` and `${folder}:${id}/${subId}` keys left open on this device; a missing or broken value means all closed. */
function readOpen(): Set<string> {
    try {
        const parsed: unknown = JSON.parse(localStorage.getItem(OPEN_KEY) ?? "[]");

        return new Set(
            Array.isArray(parsed) ? parsed.filter((key) => typeof key === "string") : [],
        );
    } catch {
        return new Set();
    }
}

type Toggle = (key: string, open: boolean) => void;

/**
 * One accordion row, a section's or a subsection's: depth 0 is the section, depth 1 sits one level
 * in. The children mount only while the row is open, so a closed one fetches nothing. `rows` says
 * the children are rows themselves and bring their own padding.
 */
function AccordionRow({
    depth,
    title,
    open,
    onOpenChange,
    rows = false,
    children,
}: {
    depth: 0 | 1;
    title: string;
    open: boolean;
    onOpenChange: (open: boolean) => void;
    rows?: boolean;
    children: ReactNode;
}) {
    const nested = depth === 1;

    return (
        <Collapsible open={open} onOpenChange={onOpenChange}>
            <CollapsibleTrigger
                className={`text-ink hover:bg-raised focus-visible:ring-accent group flex w-full items-center justify-between gap-2 py-2.5 pr-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset ${
                    nested ? "text-meta pl-6" : "text-interface pl-3"
                }`}
            >
                {title}
                <ChevronRight className="text-muted size-4 shrink-0 transition-transform group-data-[state=open]:rotate-90" />
            </CollapsibleTrigger>
            <CollapsibleContent
                className={
                    rows
                        ? "flex flex-col"
                        : "flex flex-col gap-1.5 pt-1 pr-3 pb-3 " + (nested ? "pl-6" : "pl-3")
                }
            >
                {children}
            </CollapsibleContent>
        </Collapsible>
    );
}

/** A section's row: its component, or a list of subsection rows, each remembering its own open state. */
function SectionRow({
    item,
    session,
    open,
    onToggle,
}: {
    item: FolderSettingsSection;
    session: SettingsProps["session"];
    open: ReadonlySet<string>;
    onToggle: Toggle;
}) {
    const { folder, id, title, subsections } = item;
    const key = `${folder}:${id}`;

    if (subsections !== undefined) {
        return (
            <AccordionRow
                depth={0}
                title={title}
                open={open.has(key)}
                onOpenChange={(next) => {
                    onToggle(key, next);
                }}
                rows
            >
                <div className="divide-edge-soft border-edge-soft flex flex-col divide-y border-t">
                    {subsections.map(({ id: subId, title: subTitle, component: Sub }) => {
                        const subKey = `${key}/${subId}`;

                        return (
                            <AccordionRow
                                key={subId}
                                depth={1}
                                title={subTitle}
                                open={open.has(subKey)}
                                onOpenChange={(next) => {
                                    onToggle(subKey, next);
                                }}
                            >
                                <ItemBoundary name={subKey}>
                                    <Sub session={session} />
                                </ItemBoundary>
                            </AccordionRow>
                        );
                    })}
                </div>
            </AccordionRow>
        );
    }

    const { component: Section } = item;

    return (
        <AccordionRow
            depth={0}
            title={title}
            open={open.has(key)}
            onOpenChange={(next) => {
                onToggle(key, next);
            }}
        >
            <ItemBoundary name={key}>
                <Section session={session} />
            </ItemBoundary>
        </AccordionRow>
    );
}

/** Rebuilds `dist/` from this checkout; the shell is read from disk per request, so no restart follows. */
function BuildButton() {
    const [building, setBuilding] = useState(false);

    return (
        <button
            type="button"
            disabled={building}
            aria-busy={building}
            title={building ? "Building the web shell" : "Rebuild the web shell"}
            aria-label="Rebuild the web shell"
            className="rounded-control text-muted hover:bg-raised focus-visible:ring-accent flex size-7 items-center justify-center outline-none focus-visible:ring-2 disabled:opacity-50"
            onClick={() => {
                setBuilding(true);
                void rebuild().finally(() => {
                    setBuilding(false);
                });
            }}
        >
            {building ? (
                <LoaderCircle className="size-4 animate-spin" />
            ) : (
                <Hammer className="size-4" />
            )}
        </button>
    );
}

async function rebuild(): Promise<void> {
    try {
        const { ok, log } = await rebuildShell();

        if (ok) {
            toast.success("New build ready", {
                description: "Reload the app to load it.",
                action: {
                    label: "Reload",
                    onClick: () => {
                        window.location.reload();
                    },
                },
            });
        } else {
            toast.error("The build failed", { description: log.slice(0, 600) });
        }
    } catch {
        toast.error("Could not build. The server needs this checkout, with node_modules.");
    }
}

/** Starts a new server process; running work resumes, and the event stream reconnects on its own. */
function RestartButton() {
    return (
        <button
            type="button"
            title="Restart the server: running work resumes"
            aria-label="Restart the server"
            className="rounded-control text-muted hover:bg-raised focus-visible:ring-accent ml-auto flex size-7 items-center justify-center outline-none focus-visible:ring-2"
            onClick={() => {
                void restart();
            }}
        >
            <RotateCw className="size-4" />
        </button>
    );
}

async function restart(): Promise<void> {
    try {
        await restartServer();
        toast.info("Restarting. Running work continues after the restart.");
    } catch {
        toast.error("Could not restart. Start the app with pnpm dev or pnpm start.");
    }
}

function Row({ label, value }: { label: string; value: string }) {
    return (
        <div className="flex items-baseline justify-between gap-3">
            <span className="text-meta text-faint shrink-0">{label}</span>
            <span className="text-meta text-muted min-w-0 truncate font-mono">{value}</span>
        </div>
    );
}
