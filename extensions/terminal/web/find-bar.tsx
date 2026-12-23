import { ChevronDown, ChevronUp, X } from "lucide-react";
import type { KeyboardEvent, Ref } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Hint } from "@/components/ui/tooltip";
import { Toolbar } from "@/ui/pane.tsx";

import { isFindKey } from "./find-key.ts";

/** The hits of the search: which is picked (`index`, -1 when none is) of how many (`total`). */
export type Hits = { index: number; total: number };

/** The bar under the tabs: what is looked for, which hit of how many, older and newer, and close. */
export function FindBar({
    inputRef,
    query,
    hits,
    mac,
    onQuery,
    onStep,
    onClose,
}: {
    inputRef: Ref<HTMLInputElement>;
    query: string;
    hits: Hits;
    mac: boolean;
    onQuery: (query: string) => void;
    /** Older is toward the start of the output, as a search up from the prompt goes. */
    onStep: (older: boolean) => void;
    onClose: () => void;
}) {
    const count =
        query === ""
            ? ""
            : hits.total === 0
              ? "No results"
              : hits.index < 0
                ? String(hits.total)
                : `${String(hits.index + 1)} of ${String(hits.total)}`;

    const keyed = (event: KeyboardEvent<HTMLInputElement>): void => {
        if (isFindKey(event.nativeEvent, mac)) {
            event.preventDefault();
            event.currentTarget.select();
        } else if (event.key === "Enter" || event.key === "ArrowUp") {
            event.preventDefault();
            onStep(true);
        } else if (event.key === "ArrowDown") {
            event.preventDefault();
            onStep(false);
        } else if (event.key === "Escape") {
            // One Escape closes one thing: not the expanded panel behind the bar as well.
            event.stopPropagation();
            onClose();
        }
    };

    return (
        <search>
            <Toolbar className="bg-panel">
                <Input
                    ref={inputRef}
                    value={query}
                    placeholder="Find"
                    aria-label="Find in terminal"
                    className="text-meta h-7 flex-1"
                    onChange={(event) => {
                        onQuery(event.target.value);
                    }}
                    onKeyDown={keyed}
                />
                <output className="text-meta text-muted">{count}</output>
                <Hint label="Older">
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label="Older"
                        onClick={() => {
                            onStep(true);
                        }}
                    >
                        <ChevronUp className="size-4" />
                    </Button>
                </Hint>
                <Hint label="Newer">
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label="Newer"
                        onClick={() => {
                            onStep(false);
                        }}
                    >
                        <ChevronDown className="size-4" />
                    </Button>
                </Hint>
                <Hint label="Close find">
                    <Button
                        variant="ghost"
                        size="icon-sm"
                        aria-label="Close find"
                        onClick={onClose}
                    >
                        <X className="size-4" />
                    </Button>
                </Hint>
            </Toolbar>
        </search>
    );
}
