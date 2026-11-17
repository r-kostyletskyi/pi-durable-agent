/**
 * OAuth sign-in for remote MCP servers: the credential file and the auth provider connections use.
 *
 * Adapted from `createMcpAuthProvider`, `callbackSettings`, `timedFetch` and `signInMcpServer` in
 * `@earendil-works/pi-coding-agent` (`dist/extensions/mcp/oauth.js`, MIT per its package.json), which
 * is not exported. Left out: the cross-process refresh lock, Client ID Metadata Documents and the
 * configurable client, scope and callback.
 *
 * A connection never starts a browser flow. It sends the stored access token and, after a 401, tries
 * the stored refresh token; when that is impossible it fails with `McpOAuthAuthorizationRequiredError`
 * and the user signs in from the app.
 */

import { readFile } from "node:fs/promises";

import type { AuthProvider, McpFetch } from "@earendil-works/pi-mcp";
import {
    authorizeMcp,
    McpOAuthAuthorizationRequiredError,
    McpOAuthProvider,
    OAuthError,
    OAuthRegistrationError,
    parseWwwAuthenticate,
    stepUpScope,
    type McpOAuthState,
    type McpOAuthStateStore,
    type OAuthChallenge,
    type OAuthClientInformationMixed,
    type OAuthCallbackPage,
} from "@earendil-works/pi-mcp/oauth";

import { serialize, writeJsonFile } from "../../../server/sdk.ts";
import { isRecord, messageOf } from "../../../shared/guards.ts";

/** Access tokens this close to expiry are refreshed before they are sent. */
const REFRESH_SKEW_MS = 30_000;
/** Bounds each request to the authorization server, so an unresponsive one cannot hold a connection. */
const REQUEST_TIMEOUT_MS = 15_000;
/** Redirect URI for refreshes when none is stored. Refreshing never redirects the user. */
const FALLBACK_REDIRECT_URL = "http://127.0.0.1/callback";

/** `${name}|${url}`: servers sharing a URL keep separate accounts. */
export function stateKey(name: string, url: string): string {
    return `${name}|${url}`;
}

function isState(value: unknown): value is McpOAuthState {
    return isRecord(value) && typeof value["serverUrl"] === "string";
}

/** One JSON file with the OAuth state of every server, keyed by `stateKey`. Mode 0600. */
export class OAuthFile {
    readonly #file: string;

    constructor(file: string) {
        this.#file = file;
    }

    async #read(): Promise<Record<string, McpOAuthState>> {
        let text: string;

        try {
            text = await readFile(this.#file, "utf8");
        } catch (error) {
            if (error instanceof Error && "code" in error && error.code === "ENOENT") {
                return {};
            }

            throw error;
        }

        const parsed: unknown = JSON.parse(text);
        const states: Record<string, McpOAuthState> = {};

        for (const [key, value] of Object.entries(isRecord(parsed) ? parsed : {})) {
            if (isState(value)) {
                states[key] = value;
            }
        }

        return states;
    }

    async load(key: string): Promise<McpOAuthState | undefined> {
        return (await this.#read())[key];
    }

    save(key: string, state: McpOAuthState): Promise<void> {
        return this.#change((states) => {
            states[key] = state;
        });
    }

    #change(update: (states: Record<string, McpOAuthState>) => void): Promise<void> {
        return serialize(this.#file, async () => {
            const states = await this.#read();

            update(states);
            await writeJsonFile(this.#file, states, { mode: 0o600 });
        });
    }

    /** The state of one server as the store `McpOAuthProvider` reads and writes. */
    store(key: string): McpOAuthStateStore {
        return {
            load: () => this.load(key),
            save: (state) => this.save(key, state),
        };
    }
}

/** `fetch` with a time limit per request, on top of the request's own signal. */
export function timedFetch(fetch: McpFetch = globalThis.fetch): McpFetch {
    return (input, init) => {
        const timeout = AbortSignal.timeout(REQUEST_TIMEOUT_MS);

        return fetch(input, {
            ...init,
            signal: init?.signal ? AbortSignal.any([init.signal, timeout]) : timeout,
        });
    };
}

export function registeredRedirects(client: OAuthClientInformationMixed | undefined): string[] {
    return client !== undefined && "redirect_uris" in client ? client.redirect_uris : [];
}

export const CLIENT_NAME = "pi-durable-agent";

export function provider(
    url: string,
    redirectUrl: string,
    store: McpOAuthStateStore,
    onRedirect: (target: URL) => void,
): McpOAuthProvider {
    return new McpOAuthProvider({
        serverUrl: url,
        redirectUrl,
        clientMetadata: { client_name: CLIENT_NAME },
        store,
        onRedirect,
    });
}

/**
 * Sends the stored access token, refreshes it when it is about to expire or after a 401, and throws
 * `McpOAuthAuthorizationRequiredError` when the user has to sign in. `onChallenge` hears the server's
 * challenge, so a later sign-in can use its resource metadata URL and scope.
 *
 * `adaptOAuthProvider` is not used: it would discover and register a client on every bare 401. Without
 * a refresh token this throws before `authorizeMcp` is called.
 */
export function createAuthProvider(options: {
    url: string;
    store: McpOAuthStateStore;
    onChallenge: (challenge: OAuthChallenge) => void;
}): AuthProvider {
    const { url, store } = options;
    let refreshing: Promise<void> | undefined;

    /** Replaces `stale`, the access token that expired or was rejected. */
    const refresh = (
        stale: string | undefined,
        fetch: McpFetch = globalThis.fetch,
        challenge?: OAuthChallenge,
    ): Promise<void> => {
        refreshing ??= (async () => {
            const state = await store.load();

            // Another request or a sign-in replaced it meanwhile.
            if (state?.tokens?.access_token !== stale) {
                return;
            }

            if (state?.tokens?.refresh_token === undefined) {
                throw new McpOAuthAuthorizationRequiredError();
            }

            const redirect =
                registeredRedirects(state.clientInformation)[0] ?? FALLBACK_REDIRECT_URL;
            const result = await authorizeMcp(
                provider(url, redirect, store, () => undefined),
                {
                    serverUrl: url,
                    ...(challenge?.resourceMetadataUrl === undefined
                        ? {}
                        : { resourceMetadataUrl: challenge.resourceMetadataUrl }),
                    ...(challenge?.scope === undefined ? {} : { scope: challenge.scope }),
                    fetch: timedFetch(fetch),
                },
            );

            if (result === "REDIRECT") {
                throw new McpOAuthAuthorizationRequiredError();
            }
        })().finally(() => {
            refreshing = undefined;
        });

        return refreshing;
    };

    return {
        token: async () => {
            await refreshing?.catch(() => undefined);

            const state = await store.load();
            const token = state?.tokens?.access_token;
            const expired =
                state?.tokensExpireAt !== undefined &&
                state.tokensExpireAt - REFRESH_SKEW_MS <= Date.now();

            if (!expired || state?.tokens?.refresh_token === undefined) {
                return token;
            }

            // A failed refresh sends the old token anyway: a 401 decides what happens next.
            await refresh(token).catch(() => undefined);

            return (await store.load())?.tokens?.access_token;
        },
        onUnauthorized: async (context) => {
            const challenge = parseWwwAuthenticate(
                context.response.headers.get("www-authenticate"),
            );

            options.onChallenge(challenge);

            // A refresh keeps the granted scope, so more scope needs a new sign-in.
            if (challenge.error === "insufficient_scope") {
                throw new McpOAuthAuthorizationRequiredError();
            }

            await refresh(context.token, context.fetch, challenge);
        },
    };
}

/** The scope a sign-in asks for after an `insufficient_scope` challenge; otherwise the challenge's own. */
export function signInScope(
    state: McpOAuthState | undefined,
    challenge: OAuthChallenge | undefined,
): string | undefined {
    return challenge?.error === "insufficient_scope"
        ? stepUpScope(state?.tokens?.scope, challenge.scope)
        : challenge?.scope;
}

/** A failure in words that cannot hold a token, a code or a response body. */
export function describeFailure(error: unknown): string {
    if (error instanceof OAuthRegistrationError) {
        return `client registration failed (status ${String(error.status)})`;
    }

    if (error instanceof OAuthError) {
        return `the authorization server answered "${error.code}"`;
    }

    if (error instanceof Error && error.name === "TimeoutError") {
        return "the authorization server did not answer in time";
    }

    return messageOf(error).slice(0, 200);
}

function escapeHtml(text: string): string {
    return text.replace(/[&<>"']/g, (char) => `&#${String(char.charCodeAt(0))};`);
}

/** The page the browser shows after the redirect: plain, no external assets. */
export function renderPage(page: OAuthCallbackPage): string {
    const text = page.ok
        ? "Signed in. You may close this page."
        : `Sign-in failed: ${escapeHtml(page.message)}`;

    return `<!doctype html><html lang="en"><meta charset="utf-8"><title>MCP sign-in</title><body style="font-family:sans-serif;margin:2rem"><p>${text}</p></body></html>`;
}
