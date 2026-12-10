import { invoke as tauriInvoke } from '@tauri-apps/api/core';

/** Inside the desktop app: the window talks to its Rust side. */
const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/**
 * Outside it, in `npm run dev` only, a browser tab stands in for the app so the screens can be
 * worked on with the browser's tools: one server, reached through Vite's proxy, which adds the
 * token (see vite.config.ts). A production build has no such path.
 */
async function preview<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
    if (!import.meta.env.DEV) throw 'The dashboard runs inside the desktop app.';

    switch (command) {
        case 'list_servers':
            return [{ id: 'preview', name: 'Browser preview', url: '/__horizon' }] as T;
        case 'request': {
            const path = (args.path as string[]).map(encodeURIComponent).join('/');
            const query = new URLSearchParams(args.query as [string, string][]).toString();
            const response = await fetch(`/__horizon/${path}${query ? `?${query}` : ''}`, {
                method: args.method as string,
                headers: { Accept: 'application/json' },
            });
            const body = await response.json().catch(() => null);
            if (!response.ok) throw `The server answered ${response.status}: ${body?.message ?? response.statusText}`;

            return body as T;
        }
        default:
            throw `The browser preview cannot ${command.replace('_', ' ')}: use the desktop app.`;
    }
}

export function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
    return inTauri ? tauriInvoke<T>(command, args) : preview<T>(command, args);
}
