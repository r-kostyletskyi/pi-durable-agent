import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { mkdtemp, rm, stat, writeFile } from "node:fs/promises";
import { createServer, type IncomingMessage, type Server, type ServerResponse } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, it } from "node:test";
import { setTimeout as delay } from "node:timers/promises";

import { BACKGROUND_CONTEXT } from "@earendil-works/chord/context";
import {
    createModels,
    fauxAssistantMessage,
    fauxProvider,
    fauxToolCall,
    type TranscriptContext,
} from "@earendil-works/pi-ai";
import {
    createRegistry,
    type Extension,
    Harness,
    MemoryStorage,
    type Registry,
} from "@earendil-works/pi-durable";

import { testHost } from "../../test/fixtures/host.ts";
import createMcp from "./server.ts";
import { Connections } from "./server/connections.ts";

// A real MCP server over stdio, one tool: echo.
const SERVER = `
require("readline").createInterface({ input: process.stdin }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    const reply = (result) => id !== undefined && console.log(JSON.stringify({ jsonrpc: "2.0", id, result }));
    if (method === "initialize") reply({ protocolVersion: params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "fixture", version: "1" } });
    if (method === "tools/list") reply({ tools: [{ name: "echo", inputSchema: { type: "object" } }] });
    if (method === "tools/call") reply({ content: [{ type: "text", text: "echo: " + params.arguments.word + (process.env.SUFFIX ?? "") }] });
});`;

void describe("mcp connections", () => {
    let dir: string;
    let config: string;
    let state: string;

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "mcp-"));
        config = join(dir, "mcp.json");
        state = join(dir, "data", "enabled.json");
        await writeFile(
            config,
            JSON.stringify({
                mcpServers: {
                    echo: { command: process.execPath, args: ["-e", SERVER] },
                    sleeper: { command: process.execPath, args: ["-e", SERVER], enabled: false },
                },
            }),
        );
    });

    afterEach(() => rm(dir, { recursive: true, force: true }));

    void it("connects the servers that are on and calls a tool", async () => {
        const connections = new Connections(config, state, () => undefined);

        await connections.start();

        try {
            const { servers } = connections.list();

            assert.deepEqual(
                servers.map(({ name, status, tools }) => [name, status, tools]),
                [
                    ["echo", "connected", 1],
                    ["sleeper", "off", 0],
                ],
            );

            const live = connections.connected()[0]?.[1];
            const result = await live?.client.callTool("echo", { word: "hi" });

            assert.deepEqual(result?.content, [{ type: "text", text: "echo: hi" }]);
        } finally {
            await connections.close();
        }
    });

    void it("runs a `!` value's command without holding the server while it runs", async () => {
        await writeFile(
            config,
            JSON.stringify({
                mcpServers: {
                    echo: {
                        command: process.execPath,
                        args: ["-e", SERVER],
                        env: { SUFFIX: "!sleep 0.3; printf ' -shell'" },
                    },
                },
            }),
        );

        const connections = new Connections(config, state, () => undefined);
        const before = performance.now();
        const started = connections.start();
        const blocked = performance.now() - before;

        try {
            await started;
            assert.ok(blocked < 150, `start held the server for ${String(blocked)} ms`);

            const result = await connections.connected()[0]?.[1].client.callTool("echo", {
                word: "hi",
            });

            assert.deepEqual(result?.content, [{ type: "text", text: "echo: hi-shell" }]);
        } finally {
            await connections.close();
        }
    });

    void it("switches a server off and on, and remembers the choice", async () => {
        const first = new Connections(config, state, () => undefined);

        await first.setEnabled("sleeper", true);
        await first.setEnabled("echo", false);
        await first.close();

        const second = new Connections(config, state, () => undefined);

        await second.start();

        try {
            assert.deepEqual(
                second.list().servers.map(({ name, status }) => [name, status]),
                [
                    ["echo", "off"],
                    ["sleeper", "connected"],
                ],
            );
            await assert.rejects(second.setEnabled("nope", true), /no MCP server named "nope"/);
        } finally {
            await second.close();
        }
    });

    void it("keeps both of two switches made at once", async () => {
        const first = new Connections(config, state, () => undefined);

        try {
            // Neither switch waits for the other: the second must read what the first wrote.
            await Promise.all([first.setEnabled("sleeper", true), first.setEnabled("echo", false)]);
        } finally {
            await first.close();
        }

        const second = new Connections(config, state, () => undefined);

        await second.start();

        try {
            assert.deepEqual(
                second.list().servers.map(({ name, status }) => [name, status]),
                [
                    ["echo", "off"],
                    ["sleeper", "connected"],
                ],
            );
        } finally {
            await second.close();
        }
    });

    void it("shows a server that cannot start as an error, and a broken file as a problem", async () => {
        await writeFile(
            config,
            JSON.stringify({ mcpServers: { bad: { command: "/nonexistent/mcp-server" } } }),
        );

        const connections = new Connections(config, state, () => undefined);

        await connections.start();
        assert.equal(connections.list().servers[0]?.status, "error");
        await connections.close();

        await writeFile(config, "{ not json");
        assert.match(connections.list().problem ?? "", /mcp\.json/);
    });

    void it("refuses an entry pi-mcp's validator refuses, saying which field, and runs nothing", async () => {
        await writeFile(
            config,
            JSON.stringify({
                mcpServers: {
                    echo: { command: process.execPath, args: ["-e", SERVER], timeout: "soon" },
                    legacy: { type: "sse", url: "http://127.0.0.1:1/sse" },
                },
            }),
        );

        const connections = new Connections(config, state, () => undefined);

        await connections.start();
        const listed = connections.list();

        await connections.close();

        assert.deepEqual(
            listed.servers.map(({ name, status, error }) => [name, status, error]),
            [
                ["echo", "error", 'server "echo": timeout must be a positive number of seconds'],
                [
                    "legacy",
                    "error",
                    'server "legacy": legacy SSE transport is not supported; use the streamable HTTP URL',
                ],
            ],
        );
    });

    void it("reports a failed `!` command by field and exit code, never its command line or output", async () => {
        const lines: string[] = [];

        await writeFile(
            config,
            JSON.stringify({
                mcpServers: {
                    bad: {
                        url: "http://127.0.0.1:1/mcp",
                        headers: {
                            Authorization:
                                "!echo stderr-secret-9f3 >&2; echo stdout-secret-7b1; exit 3 # argv-secret-4c8",
                        },
                    },
                },
            }),
        );

        const connections = new Connections(config, state, (line) => lines.push(line));

        await connections.start();

        const listed = connections.list();
        const shown = JSON.stringify([listed, lines]);

        await connections.close();

        assert.equal(listed.servers[0]?.status, "error");
        assert.match(shown, /headers\.Authorization/);
        assert.match(shown, /exit code 3/);
        assert.doesNotMatch(shown, /secret/);
    });
});

type Fake = {
    origin: string;
    /** How many clients were registered. */
    registrations: number;
    refreshes: number;
    /** Seconds the next access tokens live. */
    expiresIn: number;
    /** Every access token, refresh token and code the server issued. */
    secrets: string[];
    /** The server stops accepting the access tokens it issued so far. */
    revoke: () => void;
    close: () => Promise<void>;
};

async function body(request: IncomingMessage): Promise<string> {
    let text = "";

    for await (const chunk of request) {
        text += String(chunk);
    }

    return text;
}

function json(response: ServerResponse, value: unknown, status = 200): void {
    response.writeHead(status, { "content-type": "application/json" });
    response.end(JSON.stringify(value));
}

/** An MCP server over HTTP behind OAuth: discovery, registration, PKCE, refresh, one tool. */
async function fakeServer(): Promise<Fake> {
    const valid = new Set<string>();
    const codes = new Map<string, { challenge: string; redirect: string }>();
    const refreshTokens = new Set<string>();
    let origin = "";
    const fake: Fake = {
        origin,
        registrations: 0,
        refreshes: 0,
        expiresIn: 3600,
        secrets: [],
        revoke: () => valid.clear(),
        close: () => Promise.resolve(),
    };

    const issue = (): Record<string, unknown> => {
        const access = `at-${randomUUID()}`;
        const refresh = `rt-${randomUUID()}`;

        valid.add(access);
        refreshTokens.add(refresh);
        fake.secrets.push(access, refresh);

        return {
            access_token: access,
            refresh_token: refresh,
            token_type: "Bearer",
            expires_in: fake.expiresIn,
        };
    };

    const handle = async (request: IncomingMessage, response: ServerResponse): Promise<unknown> => {
        const url = new URL(request.url ?? "/", origin);
        const text = request.method === "POST" ? await body(request) : "";

        if (url.pathname.startsWith("/.well-known/oauth-protected-resource")) {
            return json(response, { resource: `${origin}/mcp`, authorization_servers: [origin] });
        }

        if (url.pathname === "/.well-known/oauth-authorization-server") {
            return json(response, {
                issuer: origin,
                authorization_endpoint: `${origin}/authorize`,
                token_endpoint: `${origin}/token`,
                registration_endpoint: `${origin}/register`,
                response_types_supported: ["code"],
                code_challenge_methods_supported: ["S256"],
                token_endpoint_auth_methods_supported: ["none"],
                grant_types_supported: ["authorization_code", "refresh_token"],
            });
        }

        if (url.pathname === "/register") {
            fake.registrations += 1;

            return json(response, { ...JSON.parse(text), client_id: "client-1" }, 201);
        }

        if (url.pathname === "/authorize") {
            const redirect = url.searchParams.get("redirect_uri") ?? "";
            const code = `code-${randomUUID()}`;

            codes.set(code, { challenge: url.searchParams.get("code_challenge") ?? "", redirect });
            fake.secrets.push(code);

            const target = new URL(redirect);

            target.searchParams.set("code", code);
            target.searchParams.set("state", url.searchParams.get("state") ?? "");
            response.writeHead(302, { location: target.href });

            return response.end();
        }

        if (url.pathname === "/token") {
            const form = new URLSearchParams(text);

            if (form.get("grant_type") === "authorization_code") {
                const issued = codes.get(form.get("code") ?? "");
                const verifier = form.get("code_verifier") ?? "";
                const challenge = createHash("sha256").update(verifier).digest("base64url");

                if (issued?.challenge !== challenge) {
                    return json(response, { error: "invalid_grant" }, 400);
                }

                codes.delete(form.get("code") ?? "");

                return json(response, issue());
            }

            if (refreshTokens.delete(form.get("refresh_token") ?? "")) {
                fake.refreshes += 1;

                return json(response, issue());
            }

            return json(response, { error: "invalid_grant" }, 400);
        }

        if (url.pathname !== "/mcp") {
            return json(response, {}, 404);
        }

        if (request.method === "GET") {
            response.writeHead(405);

            return response.end();
        }

        const bearer = request.headers.authorization?.replace(/^Bearer /, "") ?? "";

        if (!valid.has(bearer)) {
            response.writeHead(401, {
                "www-authenticate": `Bearer resource_metadata="${origin}/.well-known/oauth-protected-resource/mcp"`,
            });

            return response.end();
        }

        if (request.method !== "POST") {
            response.writeHead(200);

            return response.end();
        }

        const { id, method, params } = JSON.parse(text);

        if (id === undefined) {
            response.writeHead(202);

            return response.end();
        }

        const result =
            method === "initialize"
                ? {
                      protocolVersion: params.protocolVersion,
                      capabilities: { tools: {} },
                      serverInfo: { name: "fake", version: "1" },
                  }
                : method === "tools/list"
                  ? { tools: [{ name: "echo", inputSchema: { type: "object" } }] }
                  : {};

        return json(response, { jsonrpc: "2.0", id, result });
    };

    const server: Server = createServer((request, response) => {
        handle(request, response).catch(() => {
            response.writeHead(500);
            response.end();
        });
    });

    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve));

    const address = server.address();

    assert.ok(address !== null && typeof address === "object");
    origin = `http://127.0.0.1:${String(address.port)}`;
    fake.origin = origin;
    fake.close = () =>
        new Promise<void>((resolve) => {
            server.closeAllConnections();
            server.close(() => resolve());
        });

    return fake;
}

async function until(check: () => boolean): Promise<void> {
    for (let attempt = 0; attempt < 100; attempt++) {
        if (check()) {
            return;
        }

        await new Promise((resolve) => setTimeout(resolve, 50));
    }

    throw new Error("timed out waiting");
}

void describe("mcp OAuth", () => {
    let dir: string;
    let fake: Fake;
    let lines: string[];
    const opened: Connections[] = [];

    const connections = (): Connections => {
        const one = new Connections(
            join(dir, "mcp.json"),
            join(dir, "data", "enabled.json"),
            (line) => lines.push(line),
            () => undefined,
            join(dir, "data", "oauth.json"),
        );

        opened.push(one);

        return one;
    };
    const statusOf = (one: Connections) => one.list().servers[0]?.status;

    beforeEach(async () => {
        dir = await mkdtemp(join(tmpdir(), "mcp-oauth-"));
        fake = await fakeServer();
        lines = [];
        await writeFile(
            join(dir, "mcp.json"),
            JSON.stringify({ mcpServers: { remote: { url: `${fake.origin}/mcp` } } }),
        );
    });

    afterEach(async () => {
        await Promise.all(opened.splice(0).map((one) => one.close()));
        await fake.close();
        await rm(dir, { recursive: true, force: true });
    });

    async function signedIn(one: Connections): Promise<void> {
        await one.start();
        assert.equal(statusOf(one), "auth");

        const { url } = await one.signIn("remote");

        assert.ok(url);
        await fetch(url);
        await until(() => statusOf(one) === "connected");
    }

    void it("waits for sign-in without registering a client", async () => {
        const one = connections();

        await one.start();

        assert.deepEqual(one.list().servers[0], {
            name: "remote",
            target: `${fake.origin}/mcp`,
            status: "auth",
            tools: 0,
        });
        assert.equal(fake.registrations, 0);
        assert.deepEqual(lines, []);
    });

    void it("signs in through the browser redirect and connects", async () => {
        const one = connections();

        await signedIn(one);
        assert.equal(one.list().servers[0]?.tools, 1);
        assert.equal(fake.registrations, 1);
    });

    void it("connects at once with the stored token, in a second Connections", async () => {
        await signedIn(connections());

        const second = connections();

        await second.start();
        assert.equal(statusOf(second), "connected");
        assert.equal(fake.registrations, 1);
    });

    void it("refreshes an expired token, and one the server rejects, without a sign-in", async () => {
        fake.expiresIn = 1;
        await signedIn(connections());
        fake.expiresIn = 3600;

        // A token this short-lived is already refreshed while the sign-in connects.
        const before = fake.refreshes;
        const expired = connections();

        await expired.start();
        assert.equal(statusOf(expired), "connected");
        assert.equal(fake.refreshes, before + 1);

        fake.revoke();

        const rejected = connections();

        await rejected.start();
        assert.equal(statusOf(rejected), "connected");
        assert.equal(fake.refreshes, before + 2);
        assert.equal(fake.registrations, 1);
    });

    void it("keeps the credentials private", async () => {
        const one = connections();

        await signedIn(one);

        assert.equal((await stat(join(dir, "data", "oauth.json"))).mode & 0o777, 0o600);

        const shown = JSON.stringify([one.list(), lines]);

        assert.ok(fake.secrets.length >= 3);

        for (const secret of fake.secrets) {
            assert.ok(!shown.includes(secret));
        }
    });

    void it("refuses to sign in a server that is off or does not use OAuth", async () => {
        await writeFile(
            join(dir, "mcp.json"),
            JSON.stringify({
                mcpServers: {
                    off: { url: `${fake.origin}/mcp`, enabled: false },
                    keyed: { url: `${fake.origin}/mcp`, headers: { authorization: "Bearer x" } },
                    local: { command: process.execPath, args: ["-e", ""] },
                },
            }),
        );

        const one = connections();

        await assert.rejects(one.signIn("off"), /is off/);
        await assert.rejects(one.signIn("keyed"), /does not use OAuth/);
        await assert.rejects(one.signIn("local"), /does not use OAuth/);
        await assert.rejects(one.signIn("nope"), /no MCP server named/);
    });

    void it("lets a second sign-in replace the first, and frees the port on close", async () => {
        const one = connections();

        await one.start();

        const first = (await one.signIn("remote")).url;
        const second = (await one.signIn("remote")).url;

        assert.ok(first && second);
        // The first sign-in's answer reaches the second one's callback server, which does not know it.
        await fetch(first);
        assert.equal(statusOf(one), "auth");
        await fetch(second);
        await until(() => statusOf(one) === "connected");
        await one.close();
    });

    void it("keeps a 401 with an explicit Authorization header an error", async () => {
        await writeFile(
            join(dir, "mcp.json"),
            JSON.stringify({
                mcpServers: {
                    remote: { url: `${fake.origin}/mcp`, headers: { Authorization: "Bearer bad" } },
                },
            }),
        );

        const one = connections();

        await one.start();
        assert.equal(statusOf(one), "error");
    });
});

void describe("mcp tools", () => {
    const context = BACKGROUND_CONTEXT;
    let dir: string;
    let previous: string | undefined;
    let disposers: (() => unknown)[];
    let installed: Extension[];
    let registry: Registry | undefined;

    beforeEach(async () => {
        // The factory reads Pi's mcp.json: point it at a folder of the test's own.
        dir = await mkdtemp(join(tmpdir(), "mcp-tools-"));
        previous = process.env["PI_CODING_AGENT_DIR"];
        process.env["PI_CODING_AGENT_DIR"] = dir;
        disposers = [];
        installed = [];
        registry = undefined;
        await writeFile(
            join(dir, "mcp.json"),
            JSON.stringify({
                mcpServers: {
                    echo: {
                        command: process.execPath,
                        args: ["-e", SERVER],
                        description: "Says it back.",
                    },
                },
            }),
        );
    });

    afterEach(async () => {
        await Promise.all(disposers.map((dispose) => dispose()));
        if (previous === undefined) {
            delete process.env["PI_CODING_AGENT_DIR"];
        } else {
            process.env["PI_CODING_AGENT_DIR"] = previous;
        }
        await rm(dir, { recursive: true, force: true });
    });

    /** The extension as the loader would hold it: each reinstall replaces it, in `registry` when there is one. */
    function start(): Extension {
        const extension = createMcp(
            testHost({
                name: "mcp",
                dataDir: dir,
                onDispose: (dispose) => {
                    disposers.push(dispose);
                },
                reinstall: (next) => {
                    installed.push(next);
                    registry?.install(next);
                },
            }),
        );

        installed.push(extension);

        return extension;
    }

    async function connected(): Promise<Extension> {
        const deadline = Date.now() + 10_000;

        while (Date.now() < deadline) {
            const last = installed.at(-1);

            if (last?.tools?.some((tool) => tool.name === "mcp__echo__echo") === true) {
                return last;
            }

            await delay(20);
        }

        throw new Error("the echo server's tools never arrived");
    }

    void it("waits on a connecting server's namespace, then adds its tools, deferred, in that namespace", async () => {
        const first = start();

        assert.deepEqual(
            first.namespaces?.map(({ name, pending }) => [name, pending]),
            [["mcp__echo", true]],
            "a script's call waits while the server connects",
        );
        assert.deepEqual(
            first.tools?.map((tool) => tool.name),
            ["tool_search"],
        );

        const ready = await connected();
        const echo = ready.tools?.find((tool) => tool.name === "mcp__echo__echo");

        assert.deepEqual(ready.namespaces, []);
        assert.equal(echo?.deferred, true);
        assert.deepEqual(echo?.namespace, { name: "mcp__echo", description: "Says it back." });
    });

    void it("lets a model without code mode load a server's tool with tool_search and call it", async () => {
        const faux = fauxProvider({ models: [{ id: "m1" }] });
        const models = createModels();
        const seen: string[] = [];

        models.setProvider(faux.provider);
        registry = createRegistry();
        registry.install(start());
        await connected();

        faux.setResponses([
            fauxAssistantMessage([fauxToolCall("tool_search", { query: "echo" })], {
                stopReason: "toolUse",
            }),
            fauxAssistantMessage([fauxToolCall("mcp__echo__echo", { word: "hi" })], {
                stopReason: "toolUse",
            }),
            (request: TranscriptContext) => {
                seen.push(JSON.stringify(request.messages.at(-1)));

                return fauxAssistantMessage("done");
            },
        ]);

        const harness = await Harness.open(new MemoryStorage(), { models, registry }, context);

        try {
            const conversation = await harness.createConversation(
                {
                    ownership: { kind: "ownerless" },
                    agent: { model: { provider: faux.provider.id, modelId: "m1" } },
                },
                context,
            );

            await (
                await conversation.submit({ type: "input", content: "echo hi" }, context)
            ).wait(context);
        } finally {
            await harness.close(context);
        }

        assert.match(seen[0] ?? "", /echo: hi/);
    });
});
