/**
 * The server runs `/new`, `/model` and `/compact` only as the whole text, and expands `/skill:name request`
 * only at the start of a message. So a `/` asks for commands and skills when the whole text is `/word`
 * (nothing else in the draft), and for nothing anywhere else. Answers the word after `/` or `/skill:`,
 * lower-cased. A skill in front of a draft is asked for by the picker (see skill-picker.ts), never by typing.
 */
export function slashTrigger(text: string): string | undefined {
    return /^\/(?:skill:)?([\w-]*)$/.exec(text)?.[1]?.toLowerCase();
}
