import { useState } from 'react';

import { ShareBar } from '../components/charts';
import { AppFilter, Card, Empty, ErrorNote, HOURS_OPTIONS, JobName, Refresh, SearchBox, Select, Spinner, Td, Th, Title } from '../components/ui';
import { ago, count, duration, percent } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { useDebounced, usePoll } from '../lib/usePoll';

export function Metrics() {
    const { api, go, app: picked, apps } = useNavigation();
    const [app, setApp] = useState(picked ?? '');
    const [search, setSearch] = useState('');
    const [hours, setHours] = useState(24);
    const settled = useDebounced(search);
    const { data, error, loading, reload } = usePoll(() => api.metrics(app || null, hours, settled), [api, app, hours, settled], 30_000);

    return (
        <>
            <Title actions={<Refresh loading={loading} onClick={reload} />}>Metrics</Title>
            <div className="flex flex-wrap gap-2">
                <SearchBox value={search} onChange={setSearch} placeholder="Find a job" />
                <AppFilter value={app} apps={apps} onChange={setApp} />
                <Select label="Period" value={hours} onChange={setHours} options={HOURS_OPTIONS} />
            </div>
            <ErrorNote error={error} />
            <Card>
                {!data ? (
                    !error && <Spinner />
                ) : data.length === 0 ? (
                    <Empty>No job ran in this period.</Empty>
                ) : (
                    <table className="w-full">
                        <thead className="border-b border-hairline">
                            <tr>
                                <Th>Job</Th>
                                {!app && <Th>Application</Th>}
                                <Th right>Attempts</Th>
                                <Th right>Errors</Th>
                                <Th right>Avg run</Th>
                                <Th right>Longest run</Th>
                                <Th right>Last ended</Th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.map((metric) => (
                                <tr key={`${metric.app}:${metric.name}`} onClick={() => go('jobs', { search: metric.name }, metric.app)} className="cursor-pointer border-b border-hairline last:border-0 hover:bg-sunk">
                                    <Td>
                                        <JobName name={metric.name} />
                                    </Td>
                                    {!app && <Td muted>{metric.app}</Td>}
                                    <Td right>{count(metric.runs)}</Td>
                                    <Td right>
                                        <span className="inline-flex items-center gap-2">
                                            <ShareBar part={metric.errors} whole={metric.runs} />
                                            <span className="w-24 text-right">
                                                {count(metric.errors)} <span className="text-ink-2">({percent(metric.errors, metric.runs)})</span>
                                            </span>
                                        </span>
                                    </Td>
                                    <Td right>{duration(metric.average_runtime_ms)}</Td>
                                    <Td right>{duration(metric.max_runtime_ms)}</Td>
                                    <Td right muted>
                                        {ago(metric.last_run_at)}
                                    </Td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                )}
            </Card>
        </>
    );
}
