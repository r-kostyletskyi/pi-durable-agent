import { Bot, ChevronDown } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { Button } from "@/components/ui/button";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuRadioGroup,
    DropdownMenuRadioItem,
    DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Hint } from "@/components/ui/tooltip";
import { toast } from "@/lib/toast.ts";
import { callAction } from "@/sdk/actions.ts";
import type { ComposerProps } from "@/sdk/types.ts";

import { messageOf } from "../../../shared/guards.ts";
import { type Listing, list, select } from "../refs.ts";

const NONE = "";

/** Beside Send: the session's agent profile. Hidden while there is no profile to pick and none picked. */
export function ProfilePicker({ session, field }: ComposerProps) {
    // Tagged with its session, so a late answer for the session left behind is never shown.
    const [read, setRead] = useState<{ id: number; listing: Listing } | null>(null);
    const id = session?.id ?? null;
    const revision = session?.revision ?? 0;

    const refresh = useCallback(async () => {
        if (id === null) {
            return;
        }

        try {
            setRead({ id, listing: await callAction(list, undefined, id) });
        } catch {
            // An unreadable list keeps the picker as it was; the next open tries again.
        }
    }, [id]);

    useEffect(() => {
        // oxlint-disable-next-line react/set-state-in-effect -- the list lives on the server
        void refresh();
        // oxlint-disable-next-line react/exhaustive-effect-dependencies -- re-read when another tab picks a profile for this session
    }, [refresh, revision]);

    if (id === null || read?.id !== id) {
        return null;
    }

    const { active, profiles } = read.listing;

    if (active === null && profiles.length === 0) {
        return null;
    }

    const current = profiles.find((profile) => profile.id === active);
    const label = current?.name ?? active?.slice(active.indexOf(":") + 1) ?? "Default";
    const missing = active !== null && current === undefined;

    const choose = async (value: string) => {
        try {
            setRead({
                id,
                listing: await callAction(select, { id: value === NONE ? null : value }, id),
            });
        } catch (error) {
            toast.error(messageOf(error));
        }
    };

    return (
        <DropdownMenu
            onOpenChange={(open) => {
                if (open) {
                    void refresh();
                }
            }}
        >
            <Hint
                label={missing ? "Profile not found: no instructions are added" : "Agent profile"}
            >
                <DropdownMenuTrigger asChild>
                    <Button
                        variant="ghost"
                        aria-label="Agent profile"
                        className={`min-w-0 px-2 py-1 ${missing ? "text-warn hover:text-warn" : ""}`}
                    >
                        <Bot className={`size-3.5 ${active === null ? "" : "text-accent"}`} />
                        <span className="max-w-32 min-w-0 truncate">{label}</span>
                        <ChevronDown className="size-3.5 shrink-0" />
                    </Button>
                </DropdownMenuTrigger>
            </Hint>
            <DropdownMenuContent
                side="top"
                align="end"
                sideOffset={6}
                className="max-h-96 w-72 overflow-y-auto"
                onCloseAutoFocus={(event) => {
                    event.preventDefault();
                    field.current?.focus({ preventScroll: true });
                }}
            >
                <DropdownMenuRadioGroup
                    value={active ?? NONE}
                    onValueChange={(value) => {
                        void choose(value);
                    }}
                >
                    <DropdownMenuRadioItem value={NONE}>
                        <span className="flex flex-col">
                            <span className="text-interface text-ink">Default</span>
                            <span className="text-meta text-faint">No profile instructions</span>
                        </span>
                    </DropdownMenuRadioItem>
                    {profiles.map((profile) => (
                        <DropdownMenuRadioItem key={profile.id} value={profile.id}>
                            <span className="flex min-w-0 flex-col">
                                <span className="text-interface text-ink">{profile.name}</span>
                                <span className="text-meta text-faint line-clamp-2">
                                    {profile.source}
                                    {profile.description === "" ? "" : ` · ${profile.description}`}
                                </span>
                            </span>
                        </DropdownMenuRadioItem>
                    ))}
                </DropdownMenuRadioGroup>
            </DropdownMenuContent>
        </DropdownMenu>
    );
}
