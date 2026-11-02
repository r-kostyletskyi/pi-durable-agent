import { actionRef } from "../../shared/extension-api.ts";

/** One thing the owner wants to learn, with the day by which they want to know it. */
export type PdpTopic = {
    topic: string;
    /** `YYYY-MM-DD`, a real calendar day. */
    deadline: string;
    done: boolean;
};

export type PersonalConfig = {
    /** Free Markdown; empty adds no section. */
    instructions: string;
    pdp: { enabled: boolean; guidance: string; topics: PdpTopic[] };
};

export type PdpStatus = "done" | "overdue" | "due soon" | "planned";

/** A topic is `due soon` from this many days before its deadline, the deadline day included. */
export const DUE_SOON_DAYS = 30;

export const DEFAULT_GUIDANCE =
    "When the work touches a topic of this plan, explain it in depth as a short learning sidebar " +
    "sized to the change: what is being done, why, and how it works under the hood, not just " +
    "ready-made code. For a deeper dive into a topic, offer the `teach` skill.";

export function defaultConfig(): PersonalConfig {
    return {
        instructions: "",
        pdp: { enabled: false, guidance: DEFAULT_GUIDANCE, topics: [] },
    };
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** `2026-02-30` is not a day: the date has to survive a round trip through `Date`. */
export function isDate(value: string): boolean {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);

    if (match === null) {
        return false;
    }

    const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
    const date = new Date(Date.UTC(year, month - 1, day));

    return (
        date.getUTCFullYear() === year &&
        date.getUTCMonth() === month - 1 &&
        date.getUTCDate() === day
    );
}

/** A topic that passes: trimmed, non-empty, with a real deadline. Throws a message that names the field. */
export function parseTopic(value: unknown, where: string): PdpTopic {
    if (!isRecord(value)) {
        throw new Error(`${where} must be an object`);
    }

    const topic: unknown = value["topic"];
    const deadline: unknown = value["deadline"];
    const done: unknown = value["done"];

    if (typeof topic !== "string" || topic.trim() === "") {
        throw new Error(`${where}.topic must be a non-empty string`);
    }

    if (typeof deadline !== "string" || !isDate(deadline)) {
        throw new Error(`${where}.deadline must be a date as YYYY-MM-DD`);
    }

    if (typeof done !== "boolean") {
        throw new Error(`${where}.done must be a boolean`);
    }

    return { topic: topic.trim(), deadline, done };
}

/** Checks every field and returns a clean copy. Throws a message that names the first field that is wrong. */
export function parseConfig(value: unknown): PersonalConfig {
    if (!isRecord(value)) {
        throw new Error("the personal settings must be an object");
    }

    const instructions: unknown = value["instructions"];
    const pdp: unknown = value["pdp"];

    if (typeof instructions !== "string") {
        throw new Error("instructions must be a string");
    }

    if (!isRecord(pdp)) {
        throw new Error("pdp must be an object");
    }

    const enabled: unknown = pdp["enabled"];
    const guidance: unknown = pdp["guidance"];
    const topics: unknown = pdp["topics"];

    if (typeof enabled !== "boolean") {
        throw new Error("pdp.enabled must be a boolean");
    }

    if (typeof guidance !== "string") {
        throw new Error("pdp.guidance must be a string");
    }

    if (!Array.isArray(topics)) {
        throw new Error("pdp.topics must be an array");
    }

    return {
        instructions,
        pdp: {
            enabled,
            guidance,
            topics: topics.map((each, index) => parseTopic(each, `pdp.topics[${String(index)}]`)),
        },
    };
}

/** The local calendar day of `now` as `YYYY-MM-DD`: the day the owner means by "today". */
export function localDate(now: Date): string {
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");

    return `${String(now.getFullYear())}-${month}-${day}`;
}

function dayNumber(date: string): number {
    const [year = 0, month = 1, day = 1] = date.split("-").map(Number);

    return Date.UTC(year, month - 1, day) / 86_400_000;
}

/** Where a topic stands on `today` (`YYYY-MM-DD`); done wins, the deadline day itself is still due. */
export function statusOf(topic: PdpTopic, today: string): PdpStatus {
    if (topic.done) {
        return "done";
    }

    const left = dayNumber(topic.deadline) - dayNumber(today);

    if (left < 0) {
        return "overdue";
    }

    return left <= DUE_SOON_DAYS ? "due soon" : "planned";
}

export const getConfig = actionRef<undefined, PersonalConfig>("personal", "get", parseConfig);
export const setConfig = actionRef<PersonalConfig, PersonalConfig>("personal", "set", parseConfig);
