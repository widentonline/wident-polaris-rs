import { ChevronDown, ChevronRight, RotateCw } from 'lucide-react';
import { Fragment, useState } from 'react';

import type { Worker } from '../api/types/Worker';
import { ago, count } from '../lib/format';
import { useConfirm } from '../lib/useConfirm';
import { Button, Card, Code, Empty, Td, Th, WorkerBadge } from './ui';

/** An application's workers, with the last lines each wrote, and a restart of them all. */
export function Workers({ workers, now, onRestart, busy }: { workers: Worker[]; now: number; onRestart: () => void; busy: boolean }) {
    const [open, setOpen] = useState<string>();
    const [armed, ask] = useConfirm();

    return (
        <Card
            title="Workers"
            actions={
                <Button onClick={() => ask('restart', onRestart)} disabled={busy} title="Each worker finishes its jobs, and a fresh one starts on the code in place">
                    <RotateCw size={14} /> {armed === 'restart' ? 'Click again to restart them' : 'Restart workers'}
                </Button>
            }
        >
            {workers.length === 0 ? (
                <Empty>Polaris runs no worker for this application. Is POLARIS_SUPERVISE off?</Empty>
            ) : (
                <table className="w-full">
                    <thead className="border-b border-hairline">
                        <tr>
                            <Th>Worker</Th>
                            <Th>State</Th>
                            <Th>Works</Th>
                            <Th right>PID</Th>
                            <Th right>Started</Th>
                            <Th right>Crashes</Th>
                            <Th>Last exit</Th>
                        </tr>
                    </thead>
                    <tbody>
                        {workers.map((worker) => (
                            <Fragment key={worker.id}>
                                <tr onClick={() => setOpen(open === worker.id ? undefined : worker.id)} className="cursor-pointer border-b border-hairline last:border-0 hover:bg-sunk">
                                    <Td>
                                        <span className="inline-flex items-center gap-1.5">
                                            {open === worker.id ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                                            <code>{worker.id}</code>
                                        </span>
                                    </Td>
                                    <Td>
                                        <WorkerBadge state={worker.state} />
                                    </Td>
                                    <Td muted>
                                        {worker.queues.length > 0 ? worker.queues.join(', ') : 'default queue'}
                                        {worker.connection && ` on ${worker.connection}`} · {count(worker.concurrency)} at once
                                    </Td>
                                    <Td right muted>
                                        {worker.pid ?? '–'}
                                    </Td>
                                    <Td right muted>
                                        {worker.started_at ? ago(worker.started_at, now) : '–'}
                                    </Td>
                                    <Td right className={worker.crashes > 0 ? 'text-critical' : ''}>
                                        {count(worker.crashes)}
                                    </Td>
                                    <Td muted>{worker.last_exit ?? '–'}</Td>
                                </tr>
                                {open === worker.id && (
                                    <tr className="border-b border-hairline last:border-0">
                                        <td colSpan={7} className="px-4 py-3">
                                            {worker.output.length > 0 ? <Code>{worker.output.join('\n')}</Code> : <span className="text-ink-2">It has written nothing yet.</span>}
                                        </td>
                                    </tr>
                                )}
                            </Fragment>
                        ))}
                    </tbody>
                </table>
            )}
        </Card>
    );
}
