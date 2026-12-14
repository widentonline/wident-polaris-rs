import { SignedOut, desktop, inDesktop, web, type Method } from './transport';

import type { Batch } from './types/Batch';
import type { Done } from './types/Done';
import type { FailedJob } from './types/FailedJob';
import type { FailedJobDetail } from './types/FailedJobDetail';
import type { Fleet } from './types/Fleet';
import type { JobDetail } from './types/JobDetail';
import type { JobMetric } from './types/JobMetric';
import type { JobRun } from './types/JobRun';
import type { Me } from './types/Me';
import type { Overview } from './types/Overview';
import type { Page } from './types/Page';
import type { QueuePoint } from './types/QueuePoint';
import type { QueueSummary } from './types/QueueSummary';
import type { Worker } from './types/Worker';

export { SignedOut, inDesktop };

/** A saved Polaris, as the desktop app keeps it: its token stays in the system keychain. */
export type Server = { id: string; name: string; url: string };

export type ServerInput = { id?: string; name: string; url: string; token?: string };

type Query = Record<string, string | number | boolean | undefined | null>;

export const servers = {
    list: () => desktop<Server[]>('list_servers'),
    save: (server: ServerInput) => desktop<Server>('save_server', { server }),
    delete: (id: string) => desktop<void>('delete_server', { id }),
    check: (url: string, token: string) => desktop<Fleet>('check_server', { url, token }),
};

/** Signing in to the Polaris that serves the page. */
export const account = {
    me: () => web<Me>('GET', '/auth/me'),
    login: (email: string, password: string, remember: boolean) => web<Me>('POST', '/auth/login', [], { email, password, remember }),
    logout: () => web<Done>('POST', '/auth/logout'),
};

/**
 * The calls Polaris's API answers. In the desktop app they go through its Rust side to the server
 * picked; in a browser, to the Polaris that served the page.
 */
export function api(server: string | null) {
    const call = <T>(method: Method, path: string[], query: Query = {}) => {
        const pairs = Object.entries(query)
            .filter(([, value]) => value !== undefined && value !== null && value !== '')
            .map(([key, value]): [string, string] => [key, String(value)]);
        const segments = ['api', ...path];

        return inDesktop
            ? desktop<T>('request', { server, method, path: segments, query: pairs })
            : web<T>(method, `/${segments.map(encodeURIComponent).join('/')}`, pairs);
    };
    const app = (name: string, ...rest: string[]) => ['apps', name, ...rest];

    return {
        fleet: () => call<Fleet>('GET', ['fleet']),
        overview: (name: string) => call<Overview>('GET', app(name, 'overview')),
        workers: (name: string) => call<Worker[]>('GET', app(name, 'workers')),
        restart: (name: string) => call<Done>('POST', app(name, 'restart')),
        remove: (name: string) => call<Done>('DELETE', app(name)),

        queues: (name: string, search: string) => call<QueueSummary[]>('GET', app(name, 'queues'), { search }),
        history: (name: string, connection: string, queue: string, hours: number) =>
            call<QueuePoint[]>('GET', app(name, 'queues', connection, queue, 'history'), { hours }),
        pause: (name: string, connection: string, queue: string) => call<Done>('POST', app(name, 'queues', connection, queue, 'pause')),
        clear: (name: string, connection: string, queue: string) => call<Done>('POST', app(name, 'queues', connection, queue, 'clear')),
        resume: (name: string, connection: string, queue: string) => call<Done>('POST', app(name, 'queues', connection, queue, 'continue')),

        jobs: (filters: JobFilters, page: number) => call<Page<JobRun>>('GET', ['jobs'], { ...filters, page }),
        job: (name: string, jobId: string) => call<JobDetail>('GET', app(name, 'jobs', jobId)),
        metrics: (name: string | null, hours: number, search: string) => call<JobMetric[]>('GET', ['jobs', 'metrics'], { app: name, hours, search }),

        failed: (filters: FailedFilters, page: number) => call<Page<FailedJob>>('GET', ['failed'], { ...filters, page }),
        failedJob: (name: string, id: number) => call<FailedJobDetail>('GET', app(name, 'failed', String(id))),
        retry: (name: string, id: number) => call<Done>('POST', app(name, 'failed', String(id), 'retry')),
        retryAll: (name: string) => call<Done>('POST', app(name, 'failed', 'retry')),
        forget: (name: string, id: number) => call<Done>('DELETE', app(name, 'failed', String(id))),

        batches: (name: string | null, search: string, page: number) => call<Page<Batch>>('GET', ['batches'], { app: name, search, page }),
        retryBatch: (name: string, batchId: string) => call<Done>('POST', app(name, 'batches', batchId, 'retry')),
    };
}

export type Api = ReturnType<typeof api>;

export type JobFilters = {
    app?: string | null;
    search?: string;
    connection?: string;
    queue?: string;
    outcome?: string;
    /** One tag, whole, such as `App\Models\Order:42`. */
    tag?: string;
    /** Only the silenced runs, which the list otherwise leaves out. */
    silenced?: boolean;
    hours?: number;
    per_page?: number;
};

export type FailedFilters = { app?: string | null; search?: string; connection?: string; queue?: string; per_page?: number };

/** The words a failed call carries, ready to show. */
export function message(error: unknown): string {
    return typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong.';
}
