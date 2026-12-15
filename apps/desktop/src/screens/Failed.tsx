import { RotateCcw, Trash2 } from 'lucide-react';
import { useState } from 'react';

import { message } from '../api/client';
import type { FailedJob } from '../api/types/FailedJob';
import { AppFilter, Button, Card, Code, Drawer, Empty, ErrorNote, Field, JobName, Pager, Refresh, SearchBox, Select, Spinner, Td, Th, Title } from '../components/ui';
import { ago, dateTime } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { useConfirm } from '../lib/useConfirm';
import { useDebounced, usePoll } from '../lib/usePoll';
import { splitQueue, useQueueOptions } from './Jobs';

export function Failed() {
    const { api, focus, app: picked, apps } = useNavigation();
    const [app, setApp] = useState(picked ?? '');
    const [search, setSearch] = useState(focus.search ?? '');
    const [queue, setQueue] = useState(focus.connection && focus.queue ? `${focus.connection}:${focus.queue}` : '');
    const [page, setPage] = useState(1);
    const [open, setOpen] = useState<FailedJob>();
    const [notice, setNotice] = useState<string>();
    const { dialog, ask } = useConfirm();
    const settled = useDebounced(search);
    const queues = useQueueOptions(app);
    const [connectionName, queueName] = splitQueue(queue);

    const { data, error, loading, reload } = usePoll(
        () => api.failed({ app, search: settled, connection: connectionName, queue: queueName, per_page: 50 }, page),
        [api, app, settled, queue, page],
    );

    const run = (action: Promise<{ message: string }>, doing: string) => {
        setNotice(doing);
        return action
            .then((done) => setNotice(done.message))
            .catch((failure) => setNotice(message(failure)))
            .finally(reload);
    };

    return (
        <>
            {dialog}
            <Title
                actions={
                    <>
                        <Refresh loading={loading} onClick={reload} />
                        {app && (
                            <Button
                                onClick={() =>
                                    ask(
                                        {
                                            title: `Retry all of ${app}'s failed jobs?`,
                                            body: `Each of the ${data?.total ?? 0} goes back on its queue and leaves this list.`,
                                            confirm: 'Retry all',
                                            tone: 'primary',
                                        },
                                        () => run(api.retryAll(app), `Retrying all of ${app}'s failed jobs…`),
                                    )
                                }
                                disabled={!data || data.total === 0}
                            >
                                <RotateCcw size={14} /> Retry all
                            </Button>
                        )}
                    </>
                }
            >
                Failed jobs
            </Title>
            <div className="flex flex-wrap gap-2">
                <SearchBox
                    value={search}
                    onChange={(value) => {
                        setSearch(value);
                        setPage(1);
                    }}
                    placeholder="Find by job, job ID or error"
                />
                <AppFilter
                    value={app}
                    apps={apps}
                    onChange={(value) => {
                        setApp(value);
                        setQueue('');
                        setPage(1);
                    }}
                />
                {app && (
                    <Select
                        label="Queue"
                        value={queue}
                        onChange={(value) => {
                            setQueue(value);
                            setPage(1);
                        }}
                        options={queues}
                    />
                )}
            </div>
            {notice && <div className="rounded-md bg-sunk px-3 py-2">{notice}</div>}
            <ErrorNote error={error} />
            <Card>
                {!data ? (
                    !error && <Spinner />
                ) : data.data.length === 0 ? (
                    <Empty>{settled || queue ? 'No failed job matches.' : 'No failed jobs. Nice.'}</Empty>
                ) : (
                    <table className="w-full table-fixed">
                        <thead className="border-b border-hairline">
                            <tr>
                                <Th className="w-[55%]">Job</Th>
                                {!app && <Th className="w-32">Application</Th>}
                                <Th>Queue</Th>
                                <Th right className="w-28">
                                    Failed
                                </Th>
                                <Th right className="w-28">
                                    <span className="sr-only">Actions</span>
                                </Th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.data.map((job) => (
                                <tr key={`${job.app}:${job.id}`} onClick={() => setOpen(job)} className="cursor-pointer border-b border-hairline last:border-0 hover:bg-sunk">
                                    <Td>
                                        <div className="flex min-w-0 flex-col">
                                            <JobName name={job.name} />
                                            <span className="truncate text-critical">{job.message}</span>
                                        </div>
                                    </Td>
                                    {!app && (
                                        <Td muted className="truncate">
                                            {job.app}
                                        </Td>
                                    )}
                                    <Td muted className="truncate">
                                        {job.queue} on {job.connection}
                                    </Td>
                                    <Td right muted>
                                        <span title={dateTime(job.failed_at)}>{ago(job.failed_at)}</span>
                                    </Td>
                                    <Td right>
                                        <span className="inline-flex gap-1" onClick={(event) => event.stopPropagation()}>
                                            <button type="button" className="rounded p-1.5 text-ink-2 hover:bg-surface hover:text-ink" title="Retry" aria-label="Retry" onClick={() => run(api.retry(job.app, job.id), `Retrying ${shortName(job.name)}…`)}>
                                                <RotateCcw size={14} />
                                            </button>
                                            <button
                                                type="button"
                                                className="rounded p-1.5 text-ink-2 hover:bg-surface hover:text-critical"
                                                title="Forget"
                                                aria-label="Forget"
                                                onClick={() => ask(forgetQuestion(job), () => run(api.forget(job.app, job.id), `Forgetting ${shortName(job.name)}…`))}
                                            >
                                                <Trash2 size={14} />
                                            </button>
                                        </span>
                                    </Td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                )}
                {data && <Pager page={data.current_page} last={data.last_page} total={data.total} onPage={setPage} />}
            </Card>
            {open !== undefined && (
                <FailedDrawer
                    app={open.app}
                    id={open.id}
                    onClose={() => setOpen(undefined)}
                    onDone={(action, doing) => {
                        setOpen(undefined);
                        run(action, doing);
                    }}
                />
            )}
        </>
    );
}

function FailedDrawer({ app, id, onClose, onDone }: { app: string; id: number; onClose: () => void; onDone: (action: Promise<{ message: string }>, doing: string) => void }) {
    const { api } = useNavigation();
    const { data, error } = usePoll(() => api.failedJob(app, id), [api, app, id], null);
    const { dialog, ask } = useConfirm();

    return (
        <>
            {dialog}
            <Drawer title={data ? <JobName name={data.name} /> : 'Failed job'} onClose={onClose}>
            <ErrorNote error={error} />
            {!data ? (
                !error && <Spinner />
            ) : (
                <div className="space-y-5">
                    <div className="flex gap-2">
                        <Button tone="primary" onClick={() => onDone(api.retry(app, data.id), `Retrying ${shortName(data.name)}…`)}>
                            <RotateCcw size={14} /> Retry
                        </Button>
                        <Button tone="danger" onClick={() => ask(forgetQuestion({ app, name: data.name }), () => onDone(api.forget(app, data.id), `Forgetting ${shortName(data.name)}…`))}>
                            <Trash2 size={14} /> Forget
                        </Button>
                    </div>
                    <dl>
                        <Field label="Application">{data.app}</Field>
                        <Field label="Job ID">
                            <code>{data.job_id}</code>
                        </Field>
                        <Field label="Queue">
                            {data.queue} on {data.connection}
                        </Field>
                        <Field label="Failed at">{dateTime(data.failed_at)}</Field>
                    </dl>
                    <section>
                        <h3 className="mb-2 font-semibold">Error</h3>
                        <Code>{data.error}</Code>
                    </section>
                    <section>
                        <h3 className="mb-2 font-semibold">Payload</h3>
                        <Code>{JSON.stringify(data.payload, null, 2)}</Code>
                    </section>
                </div>
            )}
        </Drawer>
        </>
    );
}

/** The class name without its namespace. */
function shortName(name: string): string {
    return name.split('\\').pop() ?? name;
}

function forgetQuestion(job: { app: string; name: string }) {
    return {
        title: `Forget ${shortName(job.name)}?`,
        body: `It leaves ${job.app}'s failed jobs for good and cannot be retried afterwards.`,
        confirm: 'Forget',
    };
}
