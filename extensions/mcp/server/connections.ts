import { execFile } from "node:child_process";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { promisify } from "node:util";

import {
    McpAuthRequiredError,
    McpClient,
    type McpServerConfigResult,
    mcpServerSummary,
    StdioTransport,
    StreamableHttpTransport,
    type Tool,
    validateMcpServerConfig,
} from "@earendil-works/pi-mcp";
import {
    authorizeMcp,
    McpOAuthAuthorizationRequiredError,
    OAuthCallbackServer,
    type OAuthChallenge,
} from "@earendil-works/pi-mcp/oauth";

import { serialize, writeJsonFile } from "../../../server/sdk.ts";
import { isRecord, messageOf } from "../../../shared/guards.ts";
import type { McpState, ServerInfo } from "../refs.ts";
import {
    createAuthProvider,
    describeFailure,
    OAuthFile,
    provider as oauthProvider,
    registeredRedirects,
    renderPage,
    signInScope,
    stateKey,
    timedFetch,
} from "./oauth.ts";

const CALLBACK_HOST = "127.0.0.1";
const CALLBACK_PATH = "/callback";
const SIGN_IN_TIMEOUT_MS = 5 * 60_000;

const run = promisify(execFile);

type Raw = Record<string, unknown>;
type Flow = { callback?: OAuthCallbackServer };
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

/**
 * The URL of a server that signs in with OAuth: an HTTP server with no `Authorization` header, as in
 * Pi's CLI. Only the names of the headers matter, so no `!` command runs to find out.
 */
function oauthUrl(raw: Raw): string | undefined {
    if (typeof raw["command"] === "string" || typeof raw["url"] !== "string") {
        return undefined;
    }

    const headers = isRecord(raw["headers"]) ? Object.keys(raw["headers"]) : [];

    return headers.some((header) => header.toLowerCase() === "authorization")
        ? undefined
        : raw["url"];
}

async function transportOf(
    checked: McpServerConfigResult,
    auth?: ConstructorParameters<typeof StreamableHttpTransport>[0]["authProvider"],
) {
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
        ...(auth === undefined ? {} : { authProvider: auth }),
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
    readonly #oauth: OAuthFile;
    readonly #changed: () => void;
    readonly #live = new Map<string, Live>();
    /** The sign-in under way per server, if any. */
    readonly #flows = new Map<string, Flow>();
    /** The last challenge a server sent, for the sign-in that follows. */
    readonly #challenges = new Map<string, OAuthChallenge>();

    /** `changed` is called whenever a server starts connecting, connects, fails, closes or goes. */
    constructor(
        config: string,
        state: string,
        log: (line: string) => void,
        changed: () => void = () => undefined,
        oauth: string = join(dirname(state), "oauth.json"),
    ) {
        this.#config = config;
        this.#state = state;
        this.#log = log;
        this.#changed = changed;
        this.#oauth = new OAuthFile(oauth);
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
        await this.#cancel(name);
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
        await Promise.all([...this.#flows.keys()].map((name) => this.#cancel(name)));
        await Promise.all([...this.#live.keys()].map((name) => this.#drop(name)));
    }

    /** Ends the sign-in under way: its callback server is closed, and what it still does is ignored. */
    async #cancel(name: string): Promise<void> {
        const flow = this.#flows.get(name);

        this.#flows.delete(name);
        await flow?.callback?.close().catch(() => undefined);
    }

    async #reconnect(name: string): Promise<void> {
        const found = this.#servers().find(([one]) => one === name);

        await this.#drop(name);

        if (found !== undefined && this.#isOn(name, found[1])) {
            await this.#connect(name, found[1]);
        }
    }

    /**
     * Starts the sign-in of one server. Returns the page to open, or nothing when the stored refresh
     * token was enough. The rest happens in the background: the server connects once the user has
     * signed in, or shows an error.
     */
    async signIn(name: string): Promise<{ url?: string }> {
        const found = this.#servers().find(([one]) => one === name);

        if (found === undefined) {
            throw new Error(`no MCP server named "${name}"`);
        }

        if (!this.#isOn(name, found[1])) {
            throw new Error(`MCP server "${name}" is off`);
        }

        const url = oauthUrl(found[1]);

        if (url === undefined) {
            throw new Error(`MCP server "${name}" does not use OAuth sign-in`);
        }

        await this.#cancel(name);

        const flow: Flow = {};
        const current = () => this.#flows.get(name) === flow;
        const key = stateKey(name, url);
        const store = this.#oauth.store(key);

        this.#flows.set(name, flow);

        try {
            const stored = await this.#oauth.load(key);
            const registered = registeredRedirects(stored?.clientInformation)[0];
            // The registered client only works on its own redirect URI, hence its port.
            const port = registered === undefined ? 0 : Number(new URL(registered).port);
            const options = {
                host: CALLBACK_HOST,
                path: CALLBACK_PATH,
                timeoutMs: SIGN_IN_TIMEOUT_MS,
                renderPage,
            };
            let callback: OAuthCallbackServer;

            try {
                callback = await OAuthCallbackServer.listen({ ...options, port });
            } catch (error) {
                if (port === 0) {
                    throw error;
                }

                callback = await OAuthCallbackServer.listen({ ...options, port: 0 });
            }

            flow.callback = callback;

            if (!current()) {
                await callback.close().catch(() => undefined);

                return {};
            }

            if (stored !== undefined) {
                const next = { ...stored };

                // Every sign-in gets a fresh `state`. A registered client cannot use another redirect
                // URI, and its tokens belong to it.
                delete next.oauthState;

                if (!registeredRedirects(stored.clientInformation).includes(callback.redirectUrl)) {
                    delete next.clientInformation;
                    delete next.tokens;
                    delete next.tokensExpireAt;
                }

                await store.save(next);
            }

            let authorization: URL | undefined;
            const auth = oauthProvider(url, callback.redirectUrl, store, (target) => {
                authorization = target;
            });
            const challenge = this.#challenges.get(name);
            const scope = signInScope(stored, challenge);
            const request = {
                serverUrl: url,
                fetch: timedFetch(),
                ...(challenge?.resourceMetadataUrl === undefined
                    ? {}
                    : { resourceMetadataUrl: challenge.resourceMetadataUrl }),
                ...(scope === undefined ? {} : { scope }),
                ...(challenge?.error === "insufficient_scope" ? { skipRefresh: true } : {}),
            };

            if ((await authorizeMcp(auth, request)) === "AUTHORIZED") {
                if (current()) {
                    this.#flows.delete(name);
                    await callback.close().catch(() => undefined);
                    await this.#reconnect(name);
                }

                return {};
            }

            if (authorization === undefined) {
                throw new Error("the authorization server gave no sign-in page");
            }

            if (!current()) {
                return {};
            }

            const state = await auth.state();
            const path = new URL(
                authorization.searchParams.get("redirect_uri") ?? callback.redirectUrl,
            ).pathname;
            const waiting = callback.waitForCallback(state, path);

            void (async () => {
                try {
                    const { code, iss } = await waiting;

                    if (!current()) {
                        return;
                    }

                    await authorizeMcp(auth, {
                        ...request,
                        authorizationCode: code,
                        ...(iss === undefined ? {} : { iss }),
                    });

                    if (current()) {
                        this.#flows.delete(name);
                        await callback.close().catch(() => undefined);
                        await this.#reconnect(name);
                    }
                } catch (error) {
                    if (current()) {
                        this.#flows.delete(name);
                        await callback.close().catch(() => undefined);
                        this.#fail(name, describeFailure(error));
                    }
                }
            })().catch((error: unknown) => {
                this.#log(`mcp ${name}: ${describeFailure(error)}`);
            });

            return { url: authorization.href };
        } catch (error) {
            if (current()) {
                this.#flows.delete(name);
                await flow.callback?.close().catch(() => undefined);
            }

            throw error;
        }
    }

    #fail(name: string, message: string): void {
        const live = this.#live.get(name);

        if (live !== undefined) {
            live.status = "error";
            live.error = message;
        }

        this.#log(`mcp ${name}: ${message}`);
        this.#changed();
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
            const url = oauthUrl(raw);
            const transport = await transportOf(
                checked,
                url === undefined
                    ? undefined
                    : createAuthProvider({
                          url,
                          store: this.#oauth.store(stateKey(name, url)),
                          onChallenge: (challenge) => this.#challenges.set(name, challenge),
                      }),
            );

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
            const needsSignIn =
                error instanceof McpOAuthAuthorizationRequiredError ||
                (error instanceof McpAuthRequiredError && oauthUrl(raw) !== undefined);

            if (needsSignIn) {
                live.status = "auth";
            } else {
                live.status = "error";
                live.error = messageOf(error);

                // Switched off while connecting: the failure is the switch, not news.
                if (this.#live.get(name) === live) {
                    this.#log(`mcp ${name}: ${live.error}`);
                }
            }

            await client.close().catch(() => undefined);
            this.#changed();
        }
    }
}
