import { useState } from 'react';

import type { Batch } from '../api/types/Batch';
import { AppFilter, Card, Empty, ErrorNote, Pager, Refresh, SearchBox, Spinner, Td, Th, Title } from '../components/ui';
import { ago, count, dateTime } from '../lib/format';
import { useNavigation } from '../lib/navigation';
import { useDebounced, usePoll } from '../lib/usePoll';

function State({ batch }: { batch: Batch }) {
    if (batch.cancelled_at) return <span className="text-ink-2">Cancelled</span>;
    if (batch.finished_at) return batch.failed_jobs > 0 ? <span className="text-critical">Finished with failures</span> : <span className="text-good-ink">Finished</span>;

    return <span>Running</span>;
}

/** How far a batch got: done in blue, failed in red, a 2px gap between. */
function Progress({ batch }: { batch: Batch }) {
    const total = Math.max(batch.total_jobs, 1);
    const done = batch.total_jobs - batch.pending_jobs;
    const succeeded = Math.max(done - batch.failed_jobs, 0);

    return (
        <span className="flex h-2 w-40 gap-0.5 overflow-hidden rounded-full bg-sunk" role="img" aria-label={`${done} of ${batch.total_jobs} done, ${batch.failed_jobs} failed`}>
            {succeeded > 0 && <span className="h-full rounded-full bg-accent" style={{ width: `${(succeeded / total) * 100}%` }} />}
            {batch.failed_jobs > 0 && <span className="h-full rounded-full bg-critical" style={{ width: `${(batch.failed_jobs / total) * 100}%` }} />}
        </span>
    );
}

export function Batches() {
    const { api, app: picked, apps } = useNavigation();
    const [app, setApp] = useState(picked ?? '');
    const [search, setSearch] = useState('');
    const [page, setPage] = useState(1);
    const settled = useDebounced(search);
    const { data, error, loading, reload } = usePoll(() => api.batches(app || null, settled, page), [api, app, settled, page]);

    return (
        <>
            <Title actions={<Refresh loading={loading} onClick={reload} />}>Batches</Title>
            <div className="flex flex-wrap gap-2">
                <SearchBox
                    value={search}
                    onChange={(value) => {
                        setSearch(value);
                        setPage(1);
                    }}
                    placeholder="Find a batch by name or ID"
                />
                <AppFilter
                    value={app}
                    apps={apps}
                    onChange={(value) => {
                        setApp(value);
                        setPage(1);
                    }}
                />
            </div>
            <ErrorNote error={error} />
            <Card>
                {!data ? (
                    !error && <Spinner />
                ) : data.data.length === 0 ? (
                    <Empty>No batch matches.</Empty>
                ) : (
                    <table className="w-full">
                        <thead className="border-b border-hairline">
                            <tr>
                                <Th>Batch</Th>
                                {!app && <Th>Application</Th>}
                                <Th>State</Th>
                                <Th>Progress</Th>
                                <Th right>Jobs</Th>
                                <Th right>Pending</Th>
                                <Th right>Failed</Th>
                                <Th right>Created</Th>
                            </tr>
                        </thead>
                        <tbody>
                            {data.data.map((batch) => (
                                <tr key={`${batch.app}:${batch.id}`} className="border-b border-hairline last:border-0">
                                    <Td>
                                        <div className="flex flex-col">
                                            <span className="font-medium">{batch.name || 'Unnamed batch'}</span>
                                            <code className="selectable text-[11px] text-ink-2">{batch.id}</code>
                                        </div>
                                    </Td>
                                    {!app && <Td muted>{batch.app}</Td>}
                                    <Td>
                                        <State batch={batch} />
                                    </Td>
                                    <Td>
                                        <Progress batch={batch} />
                                    </Td>
                                    <Td right>{count(batch.total_jobs)}</Td>
                                    <Td right>{count(batch.pending_jobs)}</Td>
                                    <Td right className={batch.failed_jobs > 0 ? 'text-critical' : ''}>
                                        {count(batch.failed_jobs)}
                                    </Td>
                                    <Td right muted>
                                        <span title={dateTime(batch.created_at)}>{ago(batch.created_at)}</span>
                                    </Td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                )}
                {data && <Pager page={data.current_page} last={data.last_page} total={data.total} onPage={setPage} />}
            </Card>
        </>
    );
}
