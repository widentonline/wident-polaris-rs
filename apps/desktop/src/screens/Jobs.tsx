import { useState } from 'react';

import type { JobRun } from '../api/types/JobRun';
import { AppFilter, Card, Code, Drawer, Empty, ErrorNote, Field, HOURS_OPTIONS, JobName, OUTCOME_OPTIONS, OutcomeBadge, Pager, Refresh, SearchBox, Select, Spinner, Tag, Td, Th, Title } from '../components/ui';
import { ago, count, dateTime, duration } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { useDebounced, usePoll } from '../lib/usePoll';

/** The application's queues, as `connection:queue` options. With every application, none. */
export function useQueueOptions(app: string): [string, string][] {
    const { api } = useNavigation();
    const { data } = usePoll(() => (app ? api.queues(app, '') : Promise.resolve([])), [api, app], 60_000);

    return [['', 'All queues'], ...(data ?? []).map((queue): [string, string] => [`${queue.connection}:${queue.queue}`, `${queue.queue} on ${queue.connection}`])];
}

/** The `connection` and `queue` of a `connection:queue` option. */
export function splitQueue(queue: string): [string | undefined, string | undefined] {
    return queue ? [queue.slice(0, queue.indexOf(':')), queue.slice(queue.indexOf(':') + 1)] : [undefined, undefined];
}

export function Jobs() {
    const { api, focus, app: picked, apps } = useNavigation();
    const [app, setApp] = useState(picked ?? '');
    const [search, setSearch] = useState(focus.search ?? '');
    const [outcome, setOutcome] = useState(focus.outcome ?? '');
    const [tag, setTag] = useState(focus.tag ?? '');
    const [silenced, setSilenced] = useState<'' | 'silenced'>('');
    const [hours, setHours] = useState(24);
    const [queue, setQueue] = useState(focus.connection && focus.queue ? `${focus.connection}:${focus.queue}` : '');
    const [page, setPage] = useState(1);
    const [open, setOpen] = useState<JobRun>();
    const settled = useDebounced(search);
    const queues = useQueueOptions(app);
    const [connectionName, queueName] = splitQueue(queue);

    const { data, error, loading, reload } = usePoll(
        () => api.jobs({ app, search: settled, outcome, tag, silenced: silenced === 'silenced' || undefined, hours, connection: connectionName, queue: queueName, per_page: 50 }, page),
        [api, app, settled, outcome, tag, silenced, hours, queue, page],
    );
    const filter = <T,>(set: (value: T) => void) => (value: T) => {
        set(value);
        setPage(1);
    };

    return (
        <>
            <Title actions={<Refresh loading={loading} onClick={reload} />}>Jobs</Title>
            <div className="flex flex-wrap gap-2">
                <SearchBox value={search} onChange={filter(setSearch)} placeholder="Find by job, job ID, tag or error" />
                <AppFilter
                    value={app}
                    apps={apps}
                    onChange={filter((value: string) => {
                        setApp(value);
                        setQueue('');
                    })}
                />
                <Select label="Outcome" value={outcome} onChange={filter(setOutcome)} options={OUTCOME_OPTIONS} />
                {app && <Select label="Queue" value={queue} onChange={filter(setQueue)} options={queues.some(([value]) => value === queue) ? queues : [...queues, [queue, queue]]} />}
                <Select label="Period" value={hours} onChange={filter(setHours)} options={HOURS_OPTIONS} />
                <Select
                    label="Silenced jobs"
                    value={silenced}
                    onChange={filter(setSilenced)}
                    options={[
                        ['', 'Without silenced jobs'],
                        ['silenced', 'Silenced jobs only'],
                    ]}
                />
                {tag && (
                    <button type="button" title="Show every tag" className="inline-flex h-8 items-center gap-1.5 rounded-md border border-accent px-2 text-accent" onClick={() => filter(setTag)('')}>
                        Tag: <span className="max-w-64 truncate font-medium">{tag}</span>
                        <span aria-hidden>×</span>
                    </button>
                )}
            </div>
            <ErrorNote error={error} />
            <Card>
                {!data ? (
                    !error && <Spinner />
                ) : data.data.length === 0 ? (
                    <Empty>No attempt matches in this period.</Empty>
                ) : (
                    <table className="w-full table-fixed">
                        <thead className="border-b border-hairline">
                            <tr>
                                <Th className={app ? 'w-[44%]' : 'w-[34%]'}>Job</Th>
                                <Th className="w-32">
                                    <span className="sr-only">Outcome</span>
                                </Th>
                                {!app && <Th className="w-28">Application</Th>}
                                <Th>Queue</Th>
                                <Th right className="w-16">
                                    Try
                                </Th>
                                <Th right className="w-24">
                                    Run time
                                </Th>
                                <Th right className="w-28">
                                    Ended
                                </Th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.data.map((run) => (
                                <tr key={run.id} onClick={() => setOpen(run)} className="cursor-pointer border-b border-hairline last:border-0 hover:bg-sunk">
                                    <Td>
                                        <div className="flex min-w-0 flex-col">
                                            <JobName name={run.name} />
                                            {run.tags.length > 0 && (
                                                <span className="mt-0.5 flex flex-wrap gap-1">
                                                    {run.tags.map((name) => (
                                                        <Tag key={name} tag={name} onPick={filter(setTag)} />
                                                    ))}
                                                </span>
                                            )}
                                            {run.error && <span className="truncate text-critical">{run.error.split('\n')[0]}</span>}
                                        </div>
                                    </Td>
                                    <Td>
                                        <OutcomeBadge outcome={run.outcome} />
                                    </Td>
                                    {!app && (
                                        <Td muted className="truncate">
                                            {run.app}
                                        </Td>
                                    )}
                                    <Td muted className="truncate">
                                        {run.queue} on {run.connection}
                                    </Td>
                                    <Td right>
                                        {run.attempt}
                                    </Td>
                                    <Td right>
                                        {duration(run.duration_ms)}
                                    </Td>
                                    <Td right muted>
                                        <span title={dateTime(run.finished_at)}>{ago(run.finished_at)}</span>
                                    </Td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                )}
                {data && <Pager page={data.current_page} last={data.last_page} total={data.total} onPage={setPage} />}
            </Card>
            {open && <JobDrawer app={open.app} jobId={open.job_id} onClose={() => setOpen(undefined)} />}
        </>
    );
}

function Attempt({ run }: { run: JobRun }) {
    return (
        <div className="border-b border-hairline py-3 last:border-0">
            <div className="flex items-center justify-between">
                <span className="font-medium">Try {run.attempt}</span>
                <OutcomeBadge outcome={run.outcome} />
            </div>
            <div className="mt-1 text-ink-2">
                Ran {duration(run.duration_ms)}, ended {dateTime(run.finished_at)}
            </div>
            {run.error && (
                <div className="mt-2">
                    <Code>{run.error}</Code>
                </div>
            )}
        </div>
    );
}

export function JobDrawer({ app, jobId, onClose }: { app: string; jobId: string; onClose: () => void }) {
    const { api, go } = useNavigation();
    const { data, error } = usePoll(() => api.job(app, jobId), [api, app, jobId], null);
    const first = data?.attempts[0];

    return (
        <Drawer title={first ? <JobName name={first.name} /> : 'Job'} onClose={onClose}>
            <ErrorNote error={error} />
            {!data ? (
                !error && <Spinner />
            ) : (
                <div className="space-y-5">
                    <dl>
                        <Field label="Application">{data.app}</Field>
                        <Field label="Job ID">
                            <code>{data.job_id}</code>
                        </Field>
                        {first && (
                            <Field label="Queue">
                                {first.queue} on {first.connection}
                            </Field>
                        )}
                        <Field label="Attempts">{count(data.attempts.length)}</Field>
                        {first && first.tags.length > 0 && (
                            <Field label="Tags">
                                <span className="flex flex-wrap gap-1">
                                    {first.tags.map((name) => (
                                        <Tag key={name} tag={name} onPick={(picked) => go('jobs', { tag: picked }, null)} />
                                    ))}
                                </span>
                            </Field>
                        )}
                    </dl>
                    <section>
                        <h3 className="mb-1 font-semibold">Attempts</h3>
                        {data.attempts.length === 0 ? <p className="text-ink-2">No attempt is recorded: they may have been pruned.</p> : data.attempts.map((run) => <Attempt key={run.id} run={run} />)}
                    </section>
                    {data.failed && (
                        <section className="rounded-md border border-critical/40 p-3">
                            <p>This job failed for good and waits in the failed jobs.</p>
                            <button type="button" className="mt-1 text-accent hover:underline" onClick={() => go('failed', { search: data.job_id }, data.app)}>
                                Open it in Failed jobs
                            </button>
                        </section>
                    )}
                </div>
            )}
        </Drawer>
    );
}
