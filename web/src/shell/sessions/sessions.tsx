import {
    closestCenter,
    type CollisionDetection,
    DndContext,
    type DragEndEvent,
    MouseSensor,
    TouchSensor,
    useSensor,
    useSensors,
} from "@dnd-kit/core";
import { arrayMove, SortableContext, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { Archive, ArrowLeft } from "lucide-react";
import {
    memo,
    useCallback,
    useEffect,
    useMemo,
    useRef,
    useState,
    useSyncExternalStore,
} from "react";

import { Button } from "@/components/ui/button";
import { Empty } from "@/components/ui/empty";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { Hint } from "@/components/ui/tooltip";
import { useSessionFilters, useSessionMenu } from "@/extensions.ts";
import { fuzzyMatch } from "@/lib/fuzzy.ts";
import { isSheet, watchSheet } from "@/lib/narrow.ts";
import {
    cwdsOf,
    FOLDER_PAGE,
    folderSession,
    groupByFolder,
    isSection,
    layoutOrder,
    LOOSE,
    moveSection,
    moveToSection,
    openCount,
    orderedFolders,
    SECTION,
    sectionOf,
} from "@/lib/session-folders.ts";
import { holdingRow, sidebarSessions, workingChildren } from "@/lib/session-nesting.ts";
import { newestFirst } from "@/lib/session-order.ts";
import { ago, MINUTE } from "@/lib/time.ts";
import { useShellCommand } from "@/sdk/commands.ts";
import { focusComposer, restoreComposerFocus } from "@/sdk/composer.ts";
import type { StatusProps } from "@/sdk/types.ts";
import { ItemBoundary } from "@/ui/item-boundary.tsx";
import { ResizeHandle } from "@/ui/resize-handle.tsx";

import type { SessionSummary } from "../../../../shared/protocol.ts";
import { folderName } from "../session-parts.tsx";
import { FolderGroup } from "./folder-group.tsx";
import { RenameDialog } from "./rename-dialog.tsx";
import { SECTION_BLOCK, SectionHeader } from "./section-header.tsx";
import { SessionRow } from "./session-row.tsx";
import { SidebarBottom } from "./sidebar-bottom.tsx";
import { SidebarHeader } from "./sidebar-header.tsx";
import { resetWidth, savedWidth, setWidth } from "./sidebar-width.ts";
import { useFolderLayout } from "./use-folder-layout.ts";
import { useFolderShown } from "./use-folder-shown.ts";
import { useMenuRunner } from "./use-menu-runner.ts";
import { useSessionActions } from "./use-session-actions.ts";
import { useSessionSearch } from "./use-session-search.ts";
import { useSidebarCollapsed } from "./use-sidebar-collapsed.ts";

type Props = {
    /** Every session, unfiltered: the rows leave out the ones started from another session in this list. */
    sessions: SessionSummary[];
    /** Null on the home page. */
    current: number | null;
    /** The open session as extensions see it, for the area under the list. */
    session: StatusProps["session"];
    onHome: () => void;
    onArchive: (id: number, archived: boolean) => Promise<void>;
    /** Out of the list for good: the row disappears, the transcript is never shown again. */
    onDelete: (id: number) => Promise<void>;
    /** An empty name returns the session to its automatic title. */
    onRename: (id: number, name: string) => Promise<void>;
    onSelect: (id: number) => void;
    onNew: () => void;
    /** A new session in a folder, opened at once. */
    onNewIn: (cwd: string) => void;
    /** Opens an extension's page (its key, `folder:id`) in a session, for a folder header's item. */
    onOpenPage: (session: number, key: string, sub?: string) => void;
    /** Below `lg` the list is a full-screen sheet; this says whether it is showing. */
    open: boolean;
    onClose: () => void;
};

/** One list for every row without a search, so a row whose title did not change gets an equal prop. */
const NO_RANGES: [number, number][] = [];

const isBlock = (id: string | number): boolean => String(id).startsWith(SECTION_BLOCK);
/** A section lands among sections only; a folder lands on folders and headings, never on a whole section. */
const collide: CollisionDetection = (args) =>
    closestCenter({
        ...args,
        droppableContainers: args.droppableContainers.filter(
            (container) => isBlock(container.id) === isBlock(args.active.id),
        ),
    });

export const Sessions = memo(function Sessions({
    sessions,
    current,
    session: activeSession,
    onHome,
    onSelect,
    onArchive,
    onDelete,
    onRename,
    onNew,
    onNewIn,
    onOpenPage,
    open: sheet,
    onClose,
}: Props) {
    const { collapsed, toggleCollapsed, expand } = useSidebarCollapsed();
    const [archived, setArchived] = useState(false);
    // What each filter extension keeps, by id; a filter that goes away takes its entry with it.
    const [kept, setKept] = useState<
        Readonly<Record<string, ((session: SessionSummary) => boolean) | undefined>>
    >({});
    const asSheet = useSyncExternalStore(watchSheet, isSheet);
    const search = useSessionSearch(expand);
    const { searching, query, searchBox, stopSearch } = search;
    const list = useRef<HTMLDivElement>(null);
    // The keyboard walks the rows: each arrow opens the next session, Enter hands the caret to the composer.
    const [cursor, setCursor] = useState(false);
    const openRow = useCallback(
        (id: number): void => {
            onSelect(id);
            stopSearch();
        },
        [onSelect, stopSearch],
    );
    const openInFolder = useCallback(
        (cwd: string, key: string, sub?: string): void => {
            const target = folderSession(sessions, current, cwd);

            if (target !== undefined) {
                onOpenPage(target.id, key, sub);
            }
        },
        [sessions, current, onOpenPage],
    );
    const menu = useSessionMenu();
    const filters = useSessionFilters();
    const setters = useMemo(() => {
        const made = new Map<
            string,
            (match: ((session: SessionSummary) => boolean) | null) => void
        >();

        for (const { id } of filters) {
            made.set(id, (match) => {
                setKept((held) => ({ ...held, [id]: match ?? undefined }));
            });
        }

        return made;
    }, [filters]);
    const { running, runMenuItem, runFolderItem } = useMenuRunner(onOpenPage);
    const {
        pending,
        deleting,
        setDeleting,
        renaming,
        unanchored,
        renameReturn,
        registerRow,
        startRename,
        saveName,
        stopRenaming,
        changeArchive,
        confirmDelete,
        cancelDelete,
    } = useSessionActions(sessions, current, onRename, onArchive, onDelete);
    const shell = useRef<HTMLElement | null>(null);
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        setWidth(savedWidth(), false);
    }, []);
    useEffect(() => {
        const tick = setInterval(() => {
            setNow(Date.now());
        }, MINUTE);

        return () => {
            clearInterval(tick);
        };
    }, []);

    // Checked against the full list, before the folder, archive and search filters below.
    const topLevel = sidebarSessions(sessions);
    const holding = holdingRow(current, sessions);
    const { layout, setOrder, toggleFold, setLook, setSection, removeSection } = useFolderLayout();
    // The section whose name is being typed: a new one starts with its field open.
    const [naming, setNaming] = useState<string | null>(null);
    const { countOf, setCount } = useFolderShown(FOLDER_PAGE);
    const sensors = useSensors(
        // A click stays a click; a finger must rest on the header before it drags, so a scroll stays a scroll.
        useSensor(MouseSensor, { activationConstraint: { distance: 8 } }),
        useSensor(TouchSensor, { activationConstraint: { delay: 250, tolerance: 5 } }),
    );

    const keptBy = filters.flatMap(({ id }) => {
        const match = kept[id];

        return match === undefined ? [] : [match];
    });

    // The name its folder's header shows, so a search finds the sessions of a folded folder by the folder.
    const headerOf = new Map(
        orderedFolders(topLevel, layout.order).flatMap((row) =>
            cwdsOf(row).map((cwd) => [cwd, layout.folders[row.cwd]?.name ?? folderName(row.cwd)]),
        ),
    );
    const matches = topLevel
        .toSorted(newestFirst)
        .filter((session) => session.archived === archived)
        .filter((session) => keptBy.every((match) => match(session)))
        .flatMap((session) => {
            const title = session.title ?? "New session";
            const folder = session.cwd === null ? "" : (headerOf.get(session.cwd) ?? "");
            // Title first, so its offsets stay as they are; the folder's hits are shifted onto its header.
            const match = fuzzyMatch(`${title} ${folder}`, query);
            const offset = title.length + 1;

            return match === null
                ? []
                : [
                      {
                          session,
                          score: match.score,
                          ranges: match.ranges.filter(([start]) => start < title.length),
                          folder: match.ranges
                              .filter(([start]) => start >= offset)
                              .map(([start, end]): [number, number] => [
                                  start - offset,
                                  end - offset,
                              ]),
                      },
                  ];
        })
        // Without a query every score is equal, so the newest stays first either way.
        .toSorted(
            (left, right) => right.score - left.score || newestFirst(left.session, right.session),
        );
    const shown = matches.map((match) => match.session);
    const hits = new Map(matches.map((match) => [match.session.id, match.ranges]));
    const folderHits = new Map(matches.map((match) => [match.session.id, match.folder]));
    const rangesOf = (id: number): [number, number][] => {
        const ranges = hits.get(id);

        return ranges === undefined || ranges.length === 0 ? NO_RANGES : ranges;
    };
    // A header shows the hits of its best match, the first session it draws.
    const folderRangesOf = (id: number | undefined): [number, number][] => {
        const ranges = id === undefined ? undefined : folderHits.get(id);

        return ranges === undefined || ranges.length === 0 ? NO_RANGES : ranges;
    };
    const filtering = query.trim() !== "";
    const focus = holding ?? current;
    // The whole order, not the groups shown: a filter that hides a folder must not drop it from the saved order.
    const fullOrder = layoutOrder(topLevel, layout.order, layout.sections);
    const under = sectionOf(fullOrder);
    const sections = fullOrder
        .filter(isSection)
        .map((id) => ({ id, name: layout.sections[id]?.name ?? "Section" }));
    const folds = (id: string): boolean => !filtering && layout.collapsed.includes(id);
    const all = groupByFolder(topLevel, shown, layout.order).map((group) => ({
        ...group,
        section: under.get(group.cwd),
        folded: folds(group.cwd),
        open: openCount(group.sessions, countOf(group.cwd), focus, filtering),
    }));
    // Drawn top down: the folders above every section, `no folder` last of them, then each section's own.
    const drawn = [
        ...all.filter((group) => group.section === undefined),
        ...sections.flatMap(({ id }) => all.filter((group) => group.section === id)),
    ];
    // A folded section still shows the folder of the open session, so the open row never goes out of reach.
    const groups = drawn.filter(
        (group) =>
            group.section === undefined ||
            !folds(group.section) ||
            group.sessions.some((session) => session.id === focus),
    );
    // A filter keeps only the sections it found something in; without one, an empty section is where to drop.
    const narrowed = filtering || archived || keptBy.length > 0;
    const blocks = [
        { section: undefined, groups: groups.filter((group) => group.section === undefined) },
        ...sections.flatMap((section, index) => {
            const own = drawn.filter((group) => group.section === section.id);

            return narrowed && own.length === 0
                ? []
                : [
                      {
                          section: {
                              ...section,
                              index,
                              folders: own.length,
                              marked:
                                  own
                                      .flatMap((group) => group.sessions)
                                      .find((session) => session.busy) ??
                                  own
                                      .flatMap((group) => group.sessions)
                                      .find((session) => session.unseen),
                          },
                          groups: groups.filter((group) => group.section === section.id),
                      },
                  ];
        }),
    ];
    const newSection = (cwd: string): void => {
        const id = `${SECTION}${Date.now().toString(36)}`;

        setSection(id, "New section", moveToSection([...fullOrder, id], cwd, id));
        setNaming(id);
    };
    const moveTo = (cwd: string, other: string | undefined): void => {
        const from = fullOrder.indexOf(cwd);
        const to = other === undefined ? -1 : fullOrder.indexOf(other);

        if (from !== -1 && to !== -1) {
            setOrder(arrayMove(fullOrder, from, to));
        }
    };
    // Every folder and heading drawn: one sortable list across the sections, so a folder drags from one to another.
    const folderIds = blocks.flatMap((block) => [
        ...(block.section === undefined ? [] : [block.section.id]),
        ...block.groups.map((group) => group.cwd),
    ]);
    const blockIds = sections.map((section) => `${SECTION_BLOCK}${section.id}`);
    const dropped = ({ active, over }: DragEndEvent): void => {
        const id = String(active.id);

        if (over === null) {
            return;
        }

        if (isBlock(id)) {
            const by = blockIds.indexOf(String(over.id)) - blockIds.indexOf(id);

            setOrder(moveSection(fullOrder, id.slice(SECTION_BLOCK.length), by));
        } else {
            moveTo(id, String(over.id));
        }
    };
    // The rows in the order they are drawn, so stepping follows the filters, the folds and the pages opened.
    const visible = groups.flatMap((group) =>
        group.folded ? [] : group.sessions.slice(0, group.open),
    );
    const stepTo = (step: 1 | -1): void => {
        const at = visible.findIndex((session) => session.id === (holding ?? current));
        const index =
            at === -1
                ? step === 1
                    ? 0
                    : visible.length - 1
                : (at + step + visible.length) % visible.length;
        const target = visible[index];

        if (target !== undefined) {
            onSelect(target.id);
        }
    };

    useShellCommand("session.prev", () => {
        stepTo(-1);
    });
    useShellCommand("session.next", () => {
        stepTo(1);
    });
    useShellCommand("sidebar.focus", () => {
        if (!visible.some((session) => session.id === focus)) {
            stepTo(1);
        }

        setCursor(true);
    });
    useEffect(() => {
        if (cursor) {
            list.current?.querySelector<HTMLElement>(".session-row a[aria-current]")?.focus();
        }
    }, [cursor, focus]);
    // Registered again each render, so the arrows step through the rows as they are drawn now.
    useEffect(() => {
        const rows = list.current;

        if (!cursor || rows === null) {
            return undefined;
        }

        const onKey = (event: KeyboardEvent): void => {
            if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                stepTo(event.key === "ArrowDown" ? 1 : -1);
            } else if (event.key === "Enter" && event.target instanceof HTMLAnchorElement) {
                // The row is already the open session: Enter only gives the caret back.
                event.preventDefault();
                focusComposer();
            }
        };
        const onLeave = (event: FocusEvent): void => {
            if (!(event.relatedTarget instanceof Node && rows.contains(event.relatedTarget))) {
                setCursor(false);
            }
        };

        rows.addEventListener("keydown", onKey);
        rows.addEventListener("focusout", onLeave);

        return () => {
            rows.removeEventListener("keydown", onKey);
            rows.removeEventListener("focusout", onLeave);
        };
    });

    const controls = (
        <>
            {filters.map((item) => {
                const setMatch = setters.get(item.id);
                const Filter = item.component;

                return setMatch === undefined ? null : (
                    <ItemBoundary
                        key={`${item.folder}:${item.id}`}
                        name={`${item.folder}:${item.id}`}
                    >
                        <Filter setMatch={setMatch} />
                    </ItemBoundary>
                );
            })}
            <Hint label={archived ? "Back to sessions" : "Show archived sessions"}>
                <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={archived ? "Back to sessions" : "Show archived sessions"}
                    aria-pressed={archived}
                    className={archived ? "bg-raised text-ink" : ""}
                    onClick={() => {
                        setArchived(!archived);
                    }}
                >
                    {archived ? <ArrowLeft className="size-4" /> : <Archive className="size-4" />}
                </Button>
            </Hint>
        </>
    );

    const aside = (
        // 37px, not a step: the collapsed rail is 6 + a 24px row + 6, plus the 1px border.
        <aside
            ref={shell}
            data-collapsed={collapsed ? "" : undefined}
            className={`group/side border-edge-soft bg-panel flex shrink-0 flex-col border-r in-[.resizing]:transition-none lg:relative lg:w-[min(var(--sidebar-w,264px),max(264px,40vw))] lg:transition-[width] lg:duration-200 lg:ease-out lg:data-[collapsed]:w-[37px] ${
                asSheet ? "min-h-0 flex-1 border-r-0" : ""
            }`}
        >
            <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
                <SidebarHeader
                    asSheet={asSheet}
                    current={current}
                    search={search}
                    controls={controls}
                    onToggleCollapsed={toggleCollapsed}
                    onHome={onHome}
                    onNew={onNew}
                    onClose={onClose}
                />

                <ScrollArea ref={list} className="min-h-0 flex-1">
                    <nav className="p-1.5" data-keeps-focus={cursor ? "" : undefined}>
                        {shown.length === 0 ? (
                            <Empty
                                className="px-2 py-3"
                                // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- `output` is a calculation's result, and this is what a filter found
                                role="status"
                            >
                                {archived
                                    ? "No archived sessions"
                                    : query.trim() === ""
                                      ? "No sessions"
                                      : "No sessions match"}
                            </Empty>
                        ) : null}
                        <DndContext
                            sensors={sensors}
                            collisionDetection={collide}
                            onDragEnd={dropped}
                        >
                            <SortableContext
                                items={blocks.flatMap((block) =>
                                    block.section === undefined
                                        ? []
                                        : [`${SECTION_BLOCK}${block.section.id}`],
                                )}
                                strategy={verticalListSortingStrategy}
                            >
                                {blocks.map((block) => {
                                    const folders = block.groups.map((group) => {
                                        const index = groups.indexOf(group);

                                        return (
                                            <FolderGroup
                                                key={group.cwd}
                                                cwd={group.cwd}
                                                name={
                                                    layout.folders[group.cwd]?.name ??
                                                    folderName(group.cwd)
                                                }
                                                ranges={folderRangesOf(group.sessions[0]?.id)}
                                                color={layout.folders[group.cwd]?.color}
                                                sessions={group.sessions}
                                                open={group.open}
                                                folded={group.folded}
                                                searching={filtering}
                                                canMoveUp={
                                                    index > 0 && groups[index - 1]?.cwd !== LOOSE
                                                }
                                                canMoveDown={
                                                    index < groups.length - 1 &&
                                                    groups[index + 1]?.cwd !== LOOSE
                                                }
                                                sections={sections}
                                                section={group.section}
                                                onToggle={toggleFold}
                                                onNew={onNewIn}
                                                onOpenPage={openInFolder}
                                                folderSession={
                                                    folderSession(sessions, current, group.cwd)?.id
                                                }
                                                onRunItem={runFolderItem}
                                                onOpenCount={setCount}
                                                onLook={setLook}
                                                onMove={(cwd, by) => {
                                                    moveTo(cwd, groups[index + by]?.cwd);
                                                }}
                                                onSection={(cwd, section) => {
                                                    setOrder(
                                                        moveToSection(fullOrder, cwd, section),
                                                    );
                                                }}
                                                onNewSection={newSection}
                                                renderRow={(session) => (
                                                    <SessionRow
                                                        key={session.id}
                                                        session={session}
                                                        working={workingChildren(
                                                            session.id,
                                                            sessions,
                                                        )}
                                                        time={
                                                            session.activeAt === null
                                                                ? null
                                                                : ago(session.activeAt, now)
                                                        }
                                                        ranges={rangesOf(session.id)}
                                                        current={session.id === current}
                                                        holding={session.id === holding}
                                                        menu={menu}
                                                        running={running}
                                                        pending={pending}
                                                        renaming={
                                                            renaming === session.id && !unanchored
                                                        }
                                                        registerRow={registerRow}
                                                        onOpen={openRow}
                                                        onRunItem={runMenuItem}
                                                        onRename={startRename}
                                                        onRenameSave={saveName}
                                                        onRenameCancel={stopRenaming}
                                                        onArchive={changeArchive}
                                                        onDelete={setDeleting}
                                                        deleting={deleting?.id === session.id}
                                                        onConfirmDelete={confirmDelete}
                                                        onCancelDelete={cancelDelete}
                                                    />
                                                )}
                                            />
                                        );
                                    });

                                    return block.section === undefined ? (
                                        <SortableContext
                                            key="unsectioned"
                                            items={folderIds}
                                            strategy={verticalListSortingStrategy}
                                        >
                                            {folders}
                                        </SortableContext>
                                    ) : (
                                        <SectionHeader
                                            key={block.section.id}
                                            id={block.section.id}
                                            name={block.section.name}
                                            folderIds={folderIds}
                                            folders={block.section.folders}
                                            folded={folds(block.section.id)}
                                            marked={block.section.marked}
                                            renaming={naming === block.section.id}
                                            canMoveUp={block.section.index > 0}
                                            canMoveDown={block.section.index < sections.length - 1}
                                            onToggle={toggleFold}
                                            onRenameStart={setNaming}
                                            onRename={(id, name) => {
                                                setNaming(null);
                                                if (name !== null && name.trim() !== "") {
                                                    setSection(id, name.trim());
                                                }
                                            }}
                                            onMove={(id, by) => {
                                                setOrder(moveSection(fullOrder, id, by));
                                            }}
                                            onRemove={removeSection}
                                        >
                                            {folders}
                                        </SectionHeader>
                                    );
                                })}
                            </SortableContext>
                        </DndContext>
                    </nav>
                </ScrollArea>
                <SidebarBottom
                    list={list}
                    session={activeSession}
                    sessions={sessions}
                    openSession={onSelect}
                />
            </div>

            {unanchored && renaming !== null ? (
                <RenameDialog
                    id={renaming}
                    name={sessions.find((session) => session.id === renaming)?.name ?? ""}
                    pending={pending}
                    returnTo={renameReturn}
                    onSave={saveName}
                    onCancel={stopRenaming}
                />
            ) : null}

            {collapsed ? null : (
                <ResizeHandle
                    edge="right"
                    label="Resize sidebar"
                    onResize={setWidth}
                    base={savedWidth}
                    onReset={resetWidth}
                />
            )}
        </aside>
    );

    return asSheet ? (
        <Sheet
            open={sheet}
            onOpenChange={(next) => {
                if (!next) {
                    onClose();
                }
            }}
        >
            <SheetContent
                side="full"
                aria-describedby={undefined}
                // The search box closes itself on Escape; the sheet closes on the next one.
                onEscapeKeyDown={(event) => {
                    if (document.activeElement === searchBox.current && searching) {
                        event.preventDefault();
                    }
                }}
                onCloseAutoFocus={(event) => {
                    if (restoreComposerFocus("close")) {
                        event.preventDefault();
                    }
                }}
                className="border-l-0"
            >
                {aside}
            </SheetContent>
        </Sheet>
    ) : (
        aside
    );
});
