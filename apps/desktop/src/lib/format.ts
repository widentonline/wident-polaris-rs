const number = new Intl.NumberFormat();

export function count(value: number | null | undefined): string {
    return value === null || value === undefined ? '–' : number.format(value);
}

/** A run time, in the unit that keeps it short. */
export function duration(ms: number | null | undefined): string {
    if (ms === null || ms === undefined) return '–';
    if (ms < 1000) return `${Math.round(ms)} ms`;
    if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
    const minutes = Math.floor(ms / 60_000);

    return `${minutes} min ${Math.round((ms % 60_000) / 1000)} s`;
}

/** How long ago a Unix time was, from the server's clock. */
export function ago(seconds: number | null | undefined, now: number = Date.now() / 1000): string {
    if (seconds === null || seconds === undefined) return 'never';
    const elapsed = Math.max(0, Math.round(now - seconds));
    if (elapsed < 5) return 'just now';
    if (elapsed < 60) return `${elapsed} s ago`;
    if (elapsed < 3600) return `${Math.floor(elapsed / 60)} min ago`;
    if (elapsed < 86_400) return `${Math.floor(elapsed / 3600)} h ago`;

    return `${Math.floor(elapsed / 86_400)} d ago`;
}

export function dateTime(seconds: number | null | undefined): string {
    if (seconds === null || seconds === undefined) return '–';

    return new Date(seconds * 1000).toLocaleString(undefined, {
        month: 'short',
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
    });
}

export function clock(seconds: number): string {
    return new Date(seconds * 1000).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}

/** A job's class without its module path: `app::jobs::SendReceipt` reads as `SendReceipt`. */
export function shortName(name: string): string {
    const parts = name.split(/::|\\/);

    return parts[parts.length - 1] || name;
}

/** Each part of a job's module path but the last, for a muted prefix. */
export function namespace(name: string): string {
    const short = shortName(name);

    return name.length > short.length ? name.slice(0, name.length - short.length) : '';
}

export function percent(part: number, whole: number): string {
    if (whole === 0) return '0%';

    return `${((part / whole) * 100).toFixed(part / whole < 0.1 ? 1 : 0)}%`;
}
