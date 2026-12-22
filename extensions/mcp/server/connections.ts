import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { promisify } from "node:util";

import {
    McpClient,
    type McpServerConfigResult,
    mcpServerSummary,
    StdioTransport,
    StreamableHttpTransport,
    type Tool,
    validateMcpServerConfig,
} from "@earendil-works/pi-mcp";

import { serialize, writeJsonFile } from "../../../server/sdk.ts";
import { isRecord, messageOf } from "../../../shared/guards.ts";
import type { McpState, ServerInfo } from "../refs.ts";

const run = promisify(execFile);

type Raw = Record<string, unknown>;
type Live = {
    client: McpClient;
    status: ServerInfo["status"];
    error?: string;
    tools: Tool[];
    /** One line about the server: its configured `description`, else the instructions it sent. */
    summary: string;
};

/** Undefined for a missing file; a broken one throws. */
function readJson(file: string): unknown {
    try {
        return JSON.parse(readFileSync(file, "utf8"));
    } catch (error) {
        if (error instanceof Error && "code" in error && error.code === "ENOENT") {
            return undefined;
        }

        throw error;
    }
}

/** A value starting with `!` is a shell command whose output is the value, as in Pi's other config files. */
async function strings(field: string, table: unknown): Promise<Record<string, string>> {
    const values: Record<string, string> = {};

    for (const [key, value] of Object.entries(isRecord(table) ? table : {})) {
        if (typeof value !== "string") {
            continue;
        }

        if (!value.startsWith("!")) {
            values[key] = value;
            continue;
        }

        // Asynchronous: a password manager's CLI can take seconds, and the server must keep answering.
        const command = run("/bin/sh", ["-c", value.slice(1)], {
            encoding: "utf8",
            timeout: 10_000,
        });

        command.child.stdin?.end();

        // execFile's own error carries the command line and stderr, which can hold the secret, so
        // it is not passed on: not as a message and not as a cause.
        const outcome = await command.then(
            ({ stdout }) => ({ stdout }),
            (error: unknown) => ({ failed: failure(error) }),
        );

        if ("failed" in outcome) {
            throw new Error(`${field}.${key}: the "!" command failed (${outcome.failed})`);
        }

        values[key] = outcome.stdout.trim();
    }

    return values;
}

function failure(error: unknown): string {
    if (!isRecord(error)) {
        return "unknown failure";
    }

    const { code, signal } = error;

    if (typeof code === "number") {
        return `exit code ${code}`;
    }

    if (typeof signal === "string") {
        return `signal ${signal}`;
    }

    return typeof code === "string" ? `error ${code}` : "unknown failure";
}

async function transportOf(checked: McpServerConfigResult) {
    if (checked.kind === "invalid") {
        throw new Error(checked.error);
    }

    if (checked.kind === "stdio") {
        const { command, args = [], env, cwd } = checked.config;

        return new StdioTransport({
            command,
            args,
            env: await strings("env", env),
            ...(cwd === undefined ? {} : { cwd }),
        });
    }

    return new StreamableHttpTransport({
        url: checked.config.url,
        headers: await strings("headers", checked.config.headers),
    });
}

/**
 * The servers of Pi's `mcp.json` and the connection to each. The file says which servers exist and
 * their default; the switch in the app is kept apart, so Pi's own file is never written.
 */
export class Connections {
    readonly #config: string;
    readonly #state: string;
    readonly #log: (line: string) => void;
    readonly #changed: () => void;
    readonly #live = new Map<string, Live>();

    /** `changed` is called whenever a server starts connecting, connects, fails, closes or goes. */
    constructor(
        config: string,
        state: string,
        log: (line: string) => void,
        changed: () => void = () => undefined,
    ) {
        this.#config = config;
        this.#state = state;
        this.#log = log;
        this.#changed = changed;
    }

    #servers(): [string, Raw][] {
        const file = readJson(this.#config);
        const all = isRecord(file) ? file["mcpServers"] : undefined;

        return isRecord(all)
            ? Object.entries(all).filter((entry): entry is [string, Raw] => isRecord(entry[1]))
            : [];
    }

    #saved(): Record<string, unknown> {
        try {
            const saved = readJson(this.#state);

            return isRecord(saved) ? saved : {};
        } catch {
            return {};
        }
    }

    #isOn(name: string, raw: Raw): boolean {
        const saved = this.#saved()[name];

        return typeof saved === "boolean" ? saved : raw["enabled"] !== false;
    }

    /** Connects every server that is on. A failure shows in `list`; it does not throw. */
    async start(): Promise<void> {
        await Promise.all(
            this.#servers()
                .filter(([name, raw]) => this.#isOn(name, raw))
                .map(([name, raw]) => this.#connect(name, raw)),
        );
    }

    list(): McpState {
        try {
            return {
                servers: this.#servers().map(([name, raw]) => {
                    const live = this.#live.get(name);

                    return {
                        name,
                        target:
                            [raw["url"], raw["command"]].find((one) => typeof one === "string") ??
                            "",
                        status: live?.status ?? "off",
                        tools: live?.tools.length ?? 0,
                        ...(live?.error === undefined ? {} : { error: live.error }),
                    };
                }),
            };
        } catch (error) {
            return { servers: [], problem: `${this.#config}: ${messageOf(error)}` };
        }
    }

    /**
     * Saves one switch once the save before it has read and written the file. Only the read and the
     * write are held: connecting a server can take seconds and must not keep the file waiting.
     */
    #saveSwitch(name: string, enabled: boolean): Promise<void> {
        return serialize(this.#state, () =>
            writeJsonFile(this.#state, { ...this.#saved(), [name]: enabled }),
        );
    }

    /** Resolves once the connection is up or has failed. */
    async setEnabled(name: string, enabled: boolean): Promise<void> {
        const found = this.#servers().find(([one]) => one === name);

        if (found === undefined) {
            throw new Error(`no MCP server named "${name}"`);
        }

        await this.#saveSwitch(name, enabled);
        await this.#drop(name);

        if (enabled) {
            await this.#connect(name, found[1]);
        }
    }

    connected(): [string, Live][] {
        return [...this.#live].filter(([, live]) => live.status === "connected");
    }

    /** Every server that is on: connecting, connected or failed. */
    all(): [string, Live][] {
        return [...this.#live];
    }

    async close(): Promise<void> {
        await Promise.all([...this.#live.keys()].map((name) => this.#drop(name)));
    }

    async #drop(name: string): Promise<void> {
        const live = this.#live.get(name);

        this.#live.delete(name);
        if (live !== undefined) {
            this.#changed();
        }
        await live?.client.close().catch(() => undefined);
    }

    async #connect(name: string, raw: Raw): Promise<void> {
        // pi-mcp's own check of the shared `mcpServers` shape; fields it does not know are kept and ignored here.
        const checked = validateMcpServerConfig(name, raw);
        const { timeout, protocol } = checked.kind === "invalid" ? {} : checked.config;
        const client = new McpClient({
            name: "pi-durable-agent",
            version: "1",
            ...(timeout === undefined ? {} : { requestTimeoutMs: timeout * 1000 }),
            ...(protocol === undefined ? {} : { protocol }),
        });
        const described = typeof raw["description"] === "string" ? raw["description"] : undefined;
        const live: Live = {
            client,
            status: "connecting",
            tools: [],
            summary: mcpServerSummary(described, undefined),
        };

        this.#live.set(name, live);
        this.#changed();

        try {
            const transport = await transportOf(checked);

            // Switched off while a `!` command ran: connecting now would start a server nobody holds.
            if (this.#live.get(name) !== live) {
                return;
            }

            await client.connect(transport);
            live.tools = await client.listTools();
            live.summary = mcpServerSummary(described, client.instructions);
            live.status = "connected";
            client.onClose(() => {
                live.status = "error";
                live.error = "the connection closed";
                this.#changed();
            });
            this.#changed();
        } catch (error) {
            live.status = "error";
            live.error = messageOf(error);

            // Switched off while connecting: the failure is the switch, not news.
            if (this.#live.get(name) === live) {
                this.#log(`mcp ${name}: ${live.error}`);
            }

            await client.close().catch(() => undefined);
            this.#changed();
        }
    }
}
