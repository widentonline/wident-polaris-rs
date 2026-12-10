import { invoke as tauriInvoke } from '@tauri-apps/api/core';

/** Inside the desktop app: the window talks to its Rust side, which holds each server's token. */
export const inDesktop = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** The event a call sends when the server says nobody is signed in. */
export const SIGNED_OUT = 'horizon:signed-out';

/** A call the server refused because nobody is signed in. */
export class SignedOut extends Error {
    constructor() {
        super('Sign in to see the dashboard.');
    }
}

export type Method = 'GET' | 'POST' | 'DELETE';

/** The value of a cookie, for the CSRF token the framework sets. */
function cookie(name: string): string | undefined {
    const found = document.cookie.split('; ').find((entry) => entry.startsWith(`${name}=`));

    return found ? decodeURIComponent(found.slice(name.length + 1)) : undefined;
}

/**
 * In a browser, the dashboard is served by Horizon itself, so every call goes to the same origin
 * with the session cookie. `npm run dev` proxies the same paths to a Horizon (see vite.config.ts).
 */
export async function web<T>(method: Method, path: string, query: [string, string][] = [], body?: unknown): Promise<T> {
    const search = new URLSearchParams(query).toString();
    const xsrf = cookie('XSRF-TOKEN');
    const response = await fetch(`${path}${search ? `?${search}` : ''}`, {
        method,
        credentials: 'same-origin',
        headers: {
            Accept: 'application/json',
            ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
            ...(xsrf ? { 'X-XSRF-TOKEN': xsrf } : {}),
        },
        body: body === undefined ? undefined : JSON.stringify(body),
    });
    const answer = await response.json().catch(() => null);

    if (response.status === 401) {
        window.dispatchEvent(new Event(SIGNED_OUT));
        throw new SignedOut();
    }
    if (response.status === 422) throw answer?.errors ? Object.values(answer.errors).flat().join(' ') : 'Those details are not right.';
    if (response.status === 429) throw 'Too many tries: wait a minute.';
    if (!response.ok) throw `Horizon answered ${response.status}: ${answer?.message ?? response.statusText}`;

    return answer as T;
}

export function desktop<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    return tauriInvoke<T>(command, args);
}
