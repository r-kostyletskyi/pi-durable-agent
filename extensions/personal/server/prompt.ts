import { statusOf } from "../refs.ts";
import type { PersonalConfig } from "../refs.ts";

/** A table cell is one line, and a `|` in it would start another cell. */
function cell(text: string): string {
    return text.replace(/\s+/g, " ").replaceAll("|", "\\|").trim();
}

/**
 * The text of the section for a top-level session on `today` (`YYYY-MM-DD`), or undefined when there
 * is nothing to say: no instructions, and a plan that is off or has no topics.
 */
export function compose(config: PersonalConfig, today: string): string | undefined {
    const parts: string[] = [];
    const instructions = config.instructions.trim();

    if (instructions !== "") {
        parts.push(instructions);
    }

    const { enabled, guidance, topics } = config.pdp;

    if (enabled && topics.length > 0) {
        const rows = topics.map(
            (each) => `| ${cell(each.topic)} | ${each.deadline} | ${statusOf(each, today)} |`,
        );

        parts.push(
            [
                "## Personal development plan",
                ...(guidance.trim() === "" ? [] : [guidance.trim()]),
                ["| Topic | Deadline | Status |", "| --- | --- | --- |", ...rows].join("\n"),
            ].join("\n\n"),
        );
    }

    return parts.length === 0 ? undefined : parts.join("\n\n");
}
