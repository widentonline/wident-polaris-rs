import type { Fleet } from '../api/types/Fleet';
import { ThroughputChart } from '../components/charts';
import { Card, Empty, ErrorNote, HealthBadge, Refresh, RuntimeBadge, Spinner, Td, Th, Title } from '../components/ui';
import { ago, count, duration } from '../lib/format';
import { useNavigation, type Screen } from '../lib/navigation';
import type { Loaded } from '../lib/usePoll';

/**
 * Every application Polaris manages at a glance: first the ones that need a look. With `pick`,
 * the user came from a screen that shows one application, and a click opens it there.
 */
export function FleetScreen({ fleet, pick }: { fleet: Loaded<Fleet>; pick?: Screen }) {
    const { go } = useNavigation();
    const { data, error, loading, reload } = fleet;
    const order = { down: 0, degraded: 1, healthy: 2 };
    const apps = [...(data?.apps ?? [])].sort((a, b) => order[a.health] - order[b.health] || a.name.localeCompare(b.name));

    return (
        <>
            <Title actions={<Refresh loading={loading} onClick={reload} />}>{pick ? 'Pick an application' : 'Applications'}</Title>
            <ErrorNote error={error} />
            {!data ? (
                !error && <Spinner />
            ) : data.apps.length === 0 ? (
                <Card>
                    <Empty>No application has registered yet: run polaris:deployed at the end of an application's deploy script.</Empty>
                </Card>
            ) : (
                <>
                    <Card>
                        <table className="w-full">
                            <thead className="border-b border-hairline">
                                <tr>
                                    <Th>Application</Th>
                                    <Th>Health</Th>
                                    <Th right>Workers</Th>
                                    <Th right>Pending</Th>
                                    <Th right>Oldest waits</Th>
                                    <Th right>Attempts, 1 h</Th>
                                    <Th right>Errors, 1 h</Th>
                                    <Th right>Failed</Th>
                                    <Th right>Last attempt</Th>
                                    <Th right>Deployed</Th>
                                </tr>
                            </thead>
                            <tbody>
                                {apps.map((app) => {
                                    const running = app.workers.filter((worker) => worker.state === 'running').length;
                                    const slots = app.workers.filter((worker) => worker.state !== 'stopping').length;

                                    return (
                                        <tr
                                            key={app.name}
                                            onClick={() => go(pick ?? 'dashboard', {}, app.name)}
                                            className="cursor-pointer border-b border-hairline align-top last:border-0 hover:bg-sunk"
                                        >
                                            <Td>
                                                <div className="flex items-center gap-2">
                                                    <span className="font-medium">{app.name}</span>
                                                    <RuntimeBadge runtime={app.runtime} />
                                                </div>
                                                <div className="max-w-80 truncate text-ink-2" title={app.dir}>
                                                    {app.dir}
                                                </div>
                                                {app.problems.map((problem) => (
                                                    <div key={problem} className="text-ink-2">
                                                        {problem}
                                                    </div>
                                                ))}
                                                {app.paused_queues.length > 0 && <div className="text-ink-2">Paused: {app.paused_queues.join(', ')}</div>}
                                            </Td>
                                            <Td>
                                                <HealthBadge health={app.health} />
                                            </Td>
                                            <Td right>
                                                {count(running)} <span className="text-ink-2">of {count(slots)}</span>
                                            </Td>
                                            <Td right>{count(app.pending)}</Td>
                                            <Td right>{app.longest_wait_seconds === null ? <span className="text-ink-2">–</span> : app.longest_wait_seconds < 60 ? `${app.longest_wait_seconds} s` : duration(app.longest_wait_seconds * 1000)}</Td>
                                            <Td right>{count(app.processed_last_hour)}</Td>
                                            <Td right className={app.errors_last_hour > 0 ? 'text-critical' : ''}>
                                                {count(app.errors_last_hour)}
                                            </Td>
                                            <Td right className={app.failed_jobs > 0 ? 'text-critical' : ''}>
                                                {count(app.failed_jobs)}
                                            </Td>
                                            <Td right muted>
                                                {ago(app.last_run_at, data.now)}
                                            </Td>
                                            <Td right muted>
                                                {app.deployed_at ? ago(app.deployed_at, data.now) : '–'}
                                            </Td>
                                        </tr>
                                    );
                                })}
                            </tbody>
                        </table>
                    </Card>
                    {!pick && (
                        <Card title="Attempts per minute, every application">
                            <div className="p-4">
                                <ThroughputChart minutes={data.throughput} now={data.now} />
                            </div>
                        </Card>
                    )}
                </>
            )}
        </>
    );
}
