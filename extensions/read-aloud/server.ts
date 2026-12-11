/**
 * Read aloud: the browser sends the words a person selected, a piece at a time, and this server speaks
 * each with OmniVoice on this machine. No text goes to a speech service.
 */

import { join } from "node:path";

import { defineExtension } from "@earendil-works/pi-durable";

import {
    type Action,
    ActionError,
    answer,
    answerError,
    type Host,
    HttpError,
    type HttpHandler,
    readJson,
    readJsonFile,
    writeJsonFile,
} from "../../server/sdk.ts";
import { isRecord, messageOf, recordOf } from "../../shared/guards.ts";
import { FILE, isLanguage, type Language } from "./refs.ts";
import { Voice } from "./server/voice.ts";

const MAX_BODY = 64 * 1024;
const MAX_TEXT = 2000;

export const meta = {
    title: "Read aloud",
    description: "A Listen button beside Quote that speaks the selected words on this machine.",
};

const instances = new WeakMap<Host, Voice>();

export default function readAloud(host: Host) {
    const voice = new Voice();

    instances.set(host, voice);
    host.onDispose(() => {
        voice.stop();
    });

    return defineExtension({ name: host.name });
}

/** The language chosen in the Extensions dialog; Ukrainian until then, or when the file is unreadable. */
async function languageOf(dataDir: string): Promise<Language> {
    const saved = await readJsonFile(join(dataDir, FILE));
    const language = isRecord(saved) ? saved["language"] : undefined;

    return isLanguage(language) ? language : "uk";
}

function textOf(value: unknown): string {
    const text = typeof value === "string" ? value.trim() : "";

    if (text === "" || text.length > MAX_TEXT) {
        throw new HttpError(400, `The text must be 1 to ${String(MAX_TEXT)} characters.`);
    }

    return text;
}

/** The routes, under `/api/extensions/read-aloud/http/`: `warm` loads the model, `speak` answers a WAV. */
export const http =
    (host: Host): HttpHandler =>
    async ({ request, response, path }) => {
        try {
            const voice = instances.get(host);

            if (voice === undefined) {
                throw new HttpError(503, "Read aloud has not been installed.");
            }

            const body = recordOf(await readJson(request, MAX_BODY)) ?? {};
            const route = path.split("?")[0]?.replace(/^\/+|\/+$/g, "");

            if (route === "warm") {
                await voice.ready().catch((failure: unknown) => {
                    throw new HttpError(503, `The voice model did not load: ${messageOf(failure)}`);
                });
                voice.rest();
                answer(response, 200, { ok: true });

                return;
            }

            if (route !== "speak") {
                throw new HttpError(404, `No read-aloud route "${String(route)}".`);
            }

            const text = textOf(body["text"]);
            const wav = await voice
                .speak(text, await languageOf(host.dataDir))
                .catch((failure: unknown) => {
                    throw new HttpError(500, `Speaking failed: ${messageOf(failure)}`);
                });

            response.writeHead(200, { "content-type": "audio/wav", "content-length": wav.length });
            response.end(wav);
        } catch (error) {
            answerError(response, error, "reading aloud failed");
        }
    };

export const actions = (host: Host): Record<string, Action> => ({
    async settings() {
        return { language: await languageOf(host.dataDir) };
    },
    async saveSettings({ args }) {
        const language = isRecord(args) ? args["language"] : undefined;

        if (!isLanguage(language)) {
            throw new ActionError("the language must be uk or en");
        }

        await writeJsonFile(join(host.dataDir, FILE), { language });

        return { language };
    },
});
