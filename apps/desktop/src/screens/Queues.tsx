import { Eraser, Pause, PauseCircle, Play } from 'lucide-react';
import { useState } from 'react';

import { message } from '../api/client';
import type { QueueSummary } from '../api/types/QueueSummary';
import { QueueHistoryChart } from '../components/charts';
import { Button, Card, Empty, ErrorNote, HOURS_OPTIONS, Refresh, SearchBox, Select, Spinner, Td, Th, Title } from '../components/ui';
import { count, duration } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { useConfirm } from '../lib/useConfirm';
import { useDebounced, usePoll } from '../lib/usePoll';

const key = (queue: { connection: string; queue: string }) => `${queue.connection}:${queue.queue}`;

/** How long the oldest pending job has waited, flagged once it reads as a backlog. */
function Wait({ seconds }: { seconds: number | null | undefined }) {
    if (seconds === null || seconds === undefined) return <span className="text-ink-2">–</span>;
    const text = seconds < 60 ? `${seconds} s` : duration(seconds * 1000);

    return seconds > 300 ? <strong className="text-critical">{text}</strong> : <>{text}</>;
}

/** A paused queue, as icon and word: its jobs wait on purpose. */
function PausedBadge() {
    return (
        <span className="ml-2 inline-flex items-center gap-1 rounded-full border border-warning/50 bg-warning/10 px-2 py-px text-[11px] font-medium">
            <PauseCircle size={12} className="text-warning" />
            Paused
        </span>
    );
}

export function QueueTable({ queues, selected, onSelect }: { queues: QueueSummary[]; selected?: string; onSelect?: (queue: QueueSummary) => void }) {
    const { go } = useNavigation();

    if (queues.length === 0) return <Empty>No queue matches.</Empty>;

    return (
        <table className="w-full">
            <thead className="border-b border-hairline">
                <tr>
                    <Th>Queue</Th>
                    <Th right>Pending</Th>
                    <Th right>Delayed</Th>
                    <Th right>Reserved</Th>
                    <Th right>Oldest waits</Th>
                    <Th right>Attempts, 1 h</Th>
                    <Th right>Errors, 1 h</Th>
                    <Th right>Avg run</Th>
                </tr>
            </thead>
            <tbody>
                {queues.map((queue) => (
                    <tr
                        key={key(queue)}
                        onClick={() => (onSelect ? onSelect(queue) : go('queues', { connection: queue.connection, queue: queue.queue }))}
                        className={`cursor-pointer border-b border-hairline last:border-0 hover:bg-sunk ${selected === key(queue) ? 'bg-sunk' : ''}`}
                    >
                        <Td>
                            <span className="font-medium">{queue.queue}</span> <span className="text-ink-2">on {queue.connection}</span>
                            {queue.paused && <PausedBadge />}
                        </Td>
                        <Td right>{queue.sizes ? count(queue.sizes.pending) : <span className="text-ink-2" title="This driver cannot count its jobs">n/a</span>}</Td>
                        <Td right>{count(queue.sizes?.delayed)}</Td>
                        <Td right>{count(queue.sizes?.reserved)}</Td>
                        <Td right>
                            <Wait seconds={queue.sizes?.wait_seconds} />
                        </Td>
                        <Td right>{count(queue.processed_last_hour)}</Td>
                        <Td right className={queue.errors_last_hour > 0 ? 'text-critical' : ''}>
                            {count(queue.errors_last_hour)}
                        </Td>
                        <Td right>{duration(queue.average_runtime_ms)}</Td>
                    </tr>
                ))}
            </tbody>
        </table>
    );
}

export function Queues({ app }: { app: string }) {
    const { api, focus, go } = useNavigation();
    const [search, setSearch] = useState('');
    const settled = useDebounced(search);
    const [selected, setSelected] = useState<{ connection: string; queue: string } | undefined>(
        focus.connection && focus.queue ? { connection: focus.connection, queue: focus.queue } : undefined,
    );
    const [hours, setHours] = useState(6);
    const [notice, setNotice] = useState<string>();
    const [busy, setBusy] = useState(false);
    const queues = usePoll(() => api.queues(app, settled), [api, app, settled]);
    const history = usePoll(
        () => (selected ? api.history(app, selected.connection, selected.queue, hours) : Promise.resolve([])),
        [api, app, selected?.connection, selected?.queue, hours],
        30_000,
    );

    const current = queues.data?.find((queue) => selected && key(queue) === key(selected));

    const { dialog, ask } = useConfirm();
    const act = (action: 'pause' | 'resume' | 'clear') => {
        if (!selected) return;
        setBusy(true);
        api[action](app, selected.connection, selected.queue)
            .then((done) => setNotice(done.message))
            .catch((failure) => setNotice(message(failure)))
            .finally(() => {
                setBusy(false);
                queues.reload();
            });
    };

    return (
        <>
            {dialog}
            <Title actions={<Refresh loading={queues.loading} onClick={queues.reload} />}>Queues of {app}</Title>
            <div className="flex gap-2">
                <SearchBox value={search} onChange={setSearch} placeholder="Find a queue or connection" />
            </div>
            <ErrorNote error={queues.error} />
            <Card>
                {queues.data ? (
                    <QueueTable queues={queues.data} selected={selected && key(selected)} onSelect={(queue) => setSelected({ connection: queue.connection, queue: queue.queue })} />
                ) : (
                    !queues.error && <Spinner />
                )}
            </Card>
            {selected ? (
                <Card
                    title={
                        <>
                            {selected.queue} <span className="font-normal text-ink-2">on {selected.connection}</span>
                            {current?.paused && <PausedBadge />}
                        </>
                    }
                    actions={
                        <>
                            <Select label="Period" value={hours} onChange={setHours} options={HOURS_OPTIONS} />
                            <Button onClick={() => go('jobs', { connection: selected.connection, queue: selected.queue })}>Its jobs</Button>
                            {current?.paused ? (
                                <Button tone="primary" onClick={() => act('resume')} disabled={busy} title="Workers take jobs from this queue again">
                                    <Play size={14} /> Continue
                                </Button>
                            ) : (
                                <Button onClick={() => act('pause')} disabled={busy} title="Workers stop taking jobs from this queue">
                                    <Pause size={14} /> Pause
                                </Button>
                            )}
                            <Button tone="danger" onClick={() =>
                                    ask({ title: `Clear ${selected.queue}?`, body: `Every job waiting on ${selected.queue} is deleted and never runs.`, confirm: 'Clear' }, () => act('clear'))
                                } disabled={busy} title="Deletes every job waiting on this queue">
                                <Eraser size={14} /> Clear
                            </Button>
                        </>
                    }
                >
                    <div className="space-y-3 p-4">
                        {notice && <div className="rounded-md bg-sunk px-3 py-2">{notice}</div>}
                        <ErrorNote error={history.error} />
                        {history.data ? <QueueHistoryChart points={history.data} /> : !history.error && <Spinner />}
                    </div>
                </Card>
            ) : (
                <p className="text-ink-2">Pick a queue to see its history, to pause it or to clear it.</p>
            )}
        </>
    );
}
