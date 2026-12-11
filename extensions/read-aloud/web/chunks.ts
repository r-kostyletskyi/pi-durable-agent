/** A piece the voice speaks at once: longer pieces cost less per second of speech, but start later. */
const MAX = 300;
/** The first piece takes sentences until it has this many characters, so the second has time to be made. */
const FIRST = 60;

// shortcut: measured on an M4 Pro at 32 steps; a slower machine gets a silence between pieces.
/** Making a piece takes about this long whatever its length… */
const OVERHEAD_S = 1.2;
/** …plus this much per second of its speech. */
const PER_SECOND_S = 0.41;
/** Speech runs at about 14 characters a second, in both languages. */
const SECONDS_PER_CHAR = 0.07;
/** The pause the voice puts after every piece. */
const PAUSE_S = 0.25;
/** The share of the time already played that the pieces still to come may take to make: one takes half as long again now and then. */
const SPARE = 0.65;

const making = (chars: number): number => OVERHEAD_S + PER_SECOND_S * chars * SECONDS_PER_CHAR;
const playing = (chars: number): number => chars * SECONDS_PER_CHAR + PAUSE_S;

/** A sentence longer than a piece, cut at the last space that fits. */
function cut(sentence: string): string[] {
    const pieces: string[] = [];
    let rest = sentence;

    while (rest.length > MAX) {
        const space = rest.lastIndexOf(" ", MAX);
        const at = space > 0 ? space : MAX;

        pieces.push(rest.slice(0, at).trim());
        rest = rest.slice(at).trim();
    }

    return [...pieces, rest];
}

/**
 * The text in the pieces it is spoken in, split at sentence ends and line breaks. The voice makes the
 * pieces one after another and playing starts when the first is made, so a piece may grow while all
 * the pieces after the first are made before the ones before them finish playing.
 */
export function chunksOf(text: string): string[] {
    const sentences = text
        .split(/(?<=[.!?…])\s+|\n+/)
        .map((sentence) => sentence.trim())
        .filter((sentence) => sentence !== "")
        .flatMap(cut);
    const chunks: string[] = [];
    // Seconds to make the closed pieces after the first, and seconds the closed pieces play.
    let made = 0;
    let played = 0;

    for (const sentence of sentences) {
        const last = chunks.at(-1);

        if (last === undefined) {
            chunks.push(sentence);

            continue;
        }

        const joined = last.length + 1 + sentence.length;
        const fits =
            chunks.length === 1
                ? last.length < FIRST && joined <= MAX
                : joined <= MAX && made + making(joined) <= SPARE * played;

        if (fits) {
            // A heading or a list item has no full stop; one keeps it from running into the next line.
            chunks[chunks.length - 1] = `${/[.!?…:;]$/.test(last) ? last : `${last}.`} ${sentence}`;
        } else {
            made += chunks.length === 1 ? 0 : making(last.length);
            played += playing(last.length);
            chunks.push(sentence);
        }
    }

    return chunks;
}
