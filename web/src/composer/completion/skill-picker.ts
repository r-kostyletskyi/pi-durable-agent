/**
 * The skill picker over a draft that already has text. The box shows `/` + a filter + a space + the original
 * draft, the list shows skills only, and a pick puts `/skill:name ` in front of the original (the server
 * expands a skill only at the start of a message). The filter is read from the text, not from the caret.
 */

/** What the box holds while the picker is open on `original`. */
export function pickerText(original: string): string {
    return `/ ${original}`;
}

/** The filter typed after the leading `/`, lower-cased; undefined once the text is no longer the picker's. */
export function pickerFilter(text: string, original: string): string | undefined {
    const head = /^\/([\w-]*) /.exec(text);

    if (head === null || text.slice(head[0].length) !== original) {
        return undefined;
    }

    return head[1]?.toLowerCase() ?? "";
}

/** What an ask to open the list does to a draft. */
export type Opening =
    /** An empty draft: write `/`, as typing it would. */
    | { kind: "slash" }
    /** The draft already is a `/word`: show its list again. */
    | { kind: "again" }
    /** Text that is not a `/word`: open the picker over it. */
    | { kind: "picker"; text: string };

export function opening(text: string): Opening {
    if (text === "") {
        return { kind: "slash" };
    }

    return /^\/(?:skill:)?[\w-]*$/.test(text) ? { kind: "again" } : { kind: "picker", text };
}

/** What the box holds after an edit while the picker is open: the edit, or the original once it broke the picker. */
export function afterEdit(value: string, original: string): string {
    return pickerFilter(value, original) === undefined && value !== "" ? original : value;
}

/** `/skill:name ` first, then the original draft; a skill the draft already starts with is replaced. */
export function placeSkill(original: string, insert: string): { text: string; caret: number } {
    const request = original.trimStart().replace(/^\/skill:\S+(?:\s+|$)/, "");

    return { text: insert + request, caret: insert.length };
}
