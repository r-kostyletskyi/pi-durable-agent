/** What the server and the browser half agree on about the settings. Browser-safe. */

import { actionRef } from "../../shared/extension-api.ts";
import { isRecord } from "../../shared/guards.ts";

/** Where the settings are kept, in the data directory. */
export const FILE = "read-aloud.json";

export const LANGUAGES = ["uk", "en"] as const;

export type Language = (typeof LANGUAGES)[number];

export function isLanguage(value: unknown): value is Language {
    return typeof value === "string" && LANGUAGES.some((one) => one === value);
}

export type Settings = { language: Language };

function parseSettings(value: unknown): Settings {
    const language = isRecord(value) ? value["language"] : undefined;

    if (!isLanguage(language)) {
        throw new Error("the language must be uk or en");
    }

    return { language };
}

/** The language the voice reads in; Ukrainian until chosen. */
export const settings = actionRef<undefined, Settings>("read-aloud", "settings", parseSettings);

/** Saves the language; the answer is what the file holds from then on. */
export const saveSettings = actionRef<Settings, Settings>(
    "read-aloud",
    "saveSettings",
    parseSettings,
);
