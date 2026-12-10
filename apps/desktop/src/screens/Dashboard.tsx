import { useState } from 'react';

import { message } from '../api/client';
import { ThroughputChart } from '../components/charts';
import { Workers } from '../components/Workers';
import { Card, ErrorNote, Refresh, Spinner, Stat, Title } from '../components/ui';
import { ago, count, duration, percent } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { usePoll } from '../lib/usePoll';
import { QueueTable } from './Queues';

export function Dashboard({ app }: { app: string }) {
    const { api, go, reloadFleet } = useNavigation();
    const { data, error, loading, reload } = usePoll(() => api.overview(app), [api, app]);
    const [notice, setNotice] = useState<string>();
    const [busy, setBusy] = useState(false);

    // A worker that has stopped shows as runs that end a while ago while jobs wait. Jobs on a
    // paused queue wait on purpose.
    const waiting = data?.queues.filter((queue) => !queue.paused).reduce((sum, queue) => sum + (queue.sizes?.pending ?? 0), 0) ?? 0;
    const paused = data?.queues.filter((queue) => queue.paused).length ?? 0;
    const idleFor = data?.last_run_at ? data.now - data.last_run_at : null;
    const stalled = waiting > 0 && (idleFor === null || idleFor > 300);

    const restart = () => {
        setBusy(true);
        api.restart(app)
            .then((done) => setNotice(done.message))
            .catch((failure) => setNotice(message(failure)))
            .finally(() => {
                setBusy(false);
                reload();
            });
    };

    const remove = () => {
        setBusy(true);
        api.remove(app)
            .then(() => {
                reloadFleet();
                go('fleet', {}, null);
            })
            .catch((failure) => {
                setNotice(message(failure));
                setBusy(false);
            });
    };

    return (
        <>
            <Title actions={<Refresh loading={loading} onClick={reload} />}>{app}</Title>
            <ErrorNote error={error} />
            {notice && <div className="rounded-md bg-sunk px-3 py-2">{notice}</div>}
            {!data ? (
                !error && <Spinner />
            ) : (
                <>
                    <div className="grid grid-cols-2 gap-3 lg:grid-cols-5">
                        <Stat label="Attempts, last hour" value={count(data.processed_last_hour)} />
                        <Stat
                            label="Errors, last hour"
                            value={count(data.errors_last_hour)}
                            hint={data.processed_last_hour > 0 ? `${percent(data.errors_last_hour, data.processed_last_hour)} of attempts` : undefined}
                            tone={data.errors_last_hour > 0 ? 'warning' : undefined}
                        />
                        <button type="button" className="text-left" onClick={() => go('failed')}>
                            <Stat label="Failed jobs" value={count(data.failed_jobs)} hint="waiting for a retry" tone={data.failed_jobs > 0 ? 'critical' : undefined} />
                        </button>
                        <Stat label="Average run time" value={duration(data.average_runtime_ms)} hint="last hour" />
                        <Stat
                            label="Last attempt ended"
                            value={ago(data.last_run_at, data.now)}
                            hint={stalled ? `${count(waiting)} jobs wait: is a worker running?` : undefined}
                            tone={stalled ? 'critical' : undefined}
                        />
                    </div>
                    <Card>
                        <div className="p-4">
                            <ThroughputChart minutes={data.throughput} now={data.now} />
                        </div>
                    </Card>
                    <Workers workers={data.workers} now={data.now} onRestart={restart} onRemove={remove} busy={busy} />
                    <Card
                        title={paused > 0 ? `Queues · ${paused} paused` : 'Queues'}
                        actions={
                            <button type="button" className="text-accent hover:underline" onClick={() => go('queues')}>
                                All queues
                            </button>
                        }
                    >
                        <QueueTable queues={data.queues} />
                    </Card>
                </>
            )}
        </>
    );
}
