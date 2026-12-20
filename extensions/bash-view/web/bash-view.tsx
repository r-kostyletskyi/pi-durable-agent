import { useMemo, useSyncExternalStore } from "react";

import { layout, split } from "../shared/layout.ts";
import { panelRows } from "../shared/view.ts";
import { CommandCode } from "./command-code.tsx";
import { currentMode, watchMode } from "./mode.ts";
import { Panels } from "./panels.tsx";

/** A bash call's command as written, laid out, or as panels, as the Extensions dialog chose for every step. */
export function BashView({ command }: { command: string }) {
    const mode = useSyncExternalStore(watchMode, currentMode);
    const parts = useMemo(() => (mode === "panels" ? split(command) : undefined), [command, mode]);

    return parts !== undefined ? (
        <Panels rows={panelRows(command, parts)} />
    ) : (
        <CommandCode command={mode === "raw" ? command : layout(command)} framed />
    );
}
