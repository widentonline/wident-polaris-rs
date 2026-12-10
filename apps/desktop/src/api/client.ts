import { invoke } from './transport';

import type { Batch } from './types/Batch';
import type { Done } from './types/Done';
import type { FailedJob } from './types/FailedJob';
import type { FailedJobDetail } from './types/FailedJobDetail';
import type { JobDetail } from './types/JobDetail';
import type { JobMetric } from './types/JobMetric';
import type { JobRun } from './types/JobRun';
import type { Overview } from './types/Overview';
import type { Page } from './types/Page';
import type { QueuePoint } from './types/QueuePoint';
import type { QueueSummary } from './types/QueueSummary';

/** A saved server, as the app keeps it: its token stays in the system keychain. */
export type Server = { id: string; name: string; url: string };

export type ServerInput = { id?: string; name: string; url: string; token?: string };

type Method = 'GET' | 'POST' | 'DELETE';
type Query = Record<string, string | number | boolean | undefined | null>;

export const servers = {
    list: () => invoke<Server[]>('list_servers'),
    save: (server: ServerInput) => invoke<Server>('save_server', { server }),
    delete: (id: string) => invoke<void>('delete_server', { id }),
    check: (url: string, token: string) => invoke<Overview>('check_server', { url, token }),
};

/** The calls one server's API answers. They go through the app's Rust side, which holds the token. */
export function api(server: string) {
    const call = <T>(method: Method, path: string[], query: Query = {}) =>
        invoke<T>('request', {
            server,
            method,
            path,
            query: Object.entries(query)
                .filter(([, value]) => value !== undefined && value !== null && value !== '')
                .map(([key, value]) => [key, String(value)]),
        });

    return {
        overview: () => call<Overview>('GET', ['overview']),
        queues: (search: string) => call<QueueSummary[]>('GET', ['queues'], { search }),
        history: (connection: string, queue: string, hours: number) =>
            call<QueuePoint[]>('GET', ['queues', connection, queue, 'history'], { hours }),
        pause: (connection: string, queue: string) => call<Done>('POST', ['queues', connection, queue, 'pause']),
        resume: (connection: string, queue: string) => call<Done>('POST', ['queues', connection, queue, 'continue']),
        jobs: (filters: JobFilters, page: number) => call<Page<JobRun>>('GET', ['jobs'], { ...filters, page }),
        job: (jobId: string) => call<JobDetail>('GET', ['jobs', jobId]),
        metrics: (hours: number, search: string) => call<JobMetric[]>('GET', ['jobs', 'metrics'], { hours, search }),
        failed: (filters: FailedFilters, page: number) =>
            call<Page<FailedJob>>('GET', ['failed'], { ...filters, page }),
        failedJob: (id: number) => call<FailedJobDetail>('GET', ['failed', String(id)]),
        retry: (id: number) => call<Done>('POST', ['failed', String(id), 'retry']),
        retryAll: () => call<Done>('POST', ['failed', 'retry']),
        forget: (id: number) => call<Done>('DELETE', ['failed', String(id)]),
        batches: (search: string, page: number) => call<Page<Batch>>('GET', ['batches'], { search, page }),
    };
}

export type Api = ReturnType<typeof api>;

export type JobFilters = {
    search?: string;
    connection?: string;
    queue?: string;
    outcome?: string;
    hours?: number;
    per_page?: number;
};

export type FailedFilters = { search?: string; connection?: string; queue?: string; per_page?: number };

/** The words a failed call carries: the Rust side sends them ready to show. */
export function message(error: unknown): string {
    return typeof error === 'string' ? error : error instanceof Error ? error.message : 'Something went wrong.';
}
