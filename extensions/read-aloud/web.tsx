import { Pause, Play, Volume2, X } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import type { WebExtension } from "@/sdk/types.ts";

import { close, faster, read, toggle, usePlayer } from "./web/player.ts";

/** A small bar over the composer while something is read: what it waits for, or play and pause, speed and close. */
function Player() {
    const { phase, rate } = usePlayer();

    if (phase === "idle") {
        return null;
    }

    const waiting = phase === "loading" || phase === "waiting";

    return (
        // Floats over the end of the transcript, just above the message box, instead of taking a row of its own.
        <fieldset
            aria-label="Read aloud"
            className="border-edge bg-panel shadow-float absolute bottom-0 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1 border p-1"
        >
            {waiting ? (
                <span className="text-meta text-muted flex h-7 items-center gap-1.5 px-2">
                    <Spinner className="size-3.5" />
                    {phase === "loading" ? "Loading the voice model…" : "Preparing…"}
                </span>
            ) : (
                <Button
                    variant="ghost"
                    size="icon"
                    aria-label={phase === "playing" ? "Pause" : "Play"}
                    onClick={toggle}
                >
                    {phase === "playing" ? (
                        <Pause className="size-4" />
                    ) : (
                        <Play className="size-4" />
                    )}
                </Button>
            )}
            <Button
                variant="ghost"
                size="sm"
                aria-label="Speed"
                onClick={faster}
                className="font-mono"
            >
                {rate}×
            </Button>
            <Button variant="ghost" size="icon" aria-label="Close" onClick={close}>
                <X className="size-4" />
            </Button>
        </fieldset>
    );
}

export default {
    selection: [{ id: "listen", label: "Listen", icon: Volume2, run: read }],
    aboveComposer: [{ id: "player", component: Player }],
} satisfies WebExtension;
