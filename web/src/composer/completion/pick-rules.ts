import type { Candidate } from "./candidate.ts";

/** What a pick of a whole-text candidate does: run an instant command, or put its text in the box and close the list. */
export type WholePick = { run: "new" | "model" } | { text: string; dismissed: string };

/**
 * The text a pick leaves is also the text the list stays closed for: a list that reopened on it would offer the
 * pick again (a `/new` that cannot run now, with an attachment, would take three Enters to send).
 */
export function wholePick(candidate: Candidate, instantOk: boolean): WholePick {
    if (candidate.instant !== undefined && instantOk) {
        return { run: candidate.instant };
    }

    return { text: candidate.insert, dismissed: candidate.insert };
}

/** The list is closed for the one text Escape or a pick closed it on; any other text opens it. */
export function listClosed(text: string, dismissed: string | null): boolean {
    return dismissed === text;
}
