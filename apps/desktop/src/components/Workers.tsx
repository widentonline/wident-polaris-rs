import { ChevronDown, ChevronRight, LogOut, RotateCw } from 'lucide-react';
import { Fragment, useState } from 'react';

import type { Worker } from '../api/types/Worker';
import { ago, count } from '../lib/format';
import { useConfirm } from '../lib/useConfirm';
import { Button, Card, Code, Empty, Td, Th, WorkerBadge } from './ui';

/**
 * An application's workers, with the last lines each wrote, a restart of them all, and taking the
 * application off Polaris.
 */
export function Workers({
    workers,
    now,
    onRestart,
    onRemove,
    busy,
}: {
    workers: Worker[];
    now: number;
    onRestart: () => void;
    onRemove: () => void;
    busy: boolean;
}) {
    const [open, setOpen] = useState<string>();
    const { dialog, ask } = useConfirm();

    return (
        <Card
            title="Workers"
            actions={
                <div className="flex gap-2">
                    {dialog}
                    <Button
                        onClick={() =>
                            ask({ title: 'Restart the workers?', body: 'Each worker finishes its jobs, and a fresh one starts on the code in place.', confirm: 'Restart', tone: 'primary' }, onRestart)
                        }
                        disabled={busy}
                        title="Each worker finishes its jobs, and a fresh one starts on the code in place"
                    >
                        <RotateCw size={14} /> Restart workers
                    </Button>
                    <Button
                        onClick={() =>
                            ask(
                                {
                                    title: 'Remove this application from Polaris?',
                                    body: "Its workers finish their jobs and stop. The application's next deploy brings it back.",
                                    confirm: 'Remove',
                                },
                                onRemove,
                            )
                        }
                        disabled={busy}
                        title="The workers finish their jobs and stop. The application's next deploy brings it back."
                    >
                        <LogOut size={14} /> Remove from Polaris
                    </Button>
                </div>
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
                            <Th right>Memory</Th>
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
                                        {worker.connection && ` on ${worker.connection}`} · {worker.concurrency > 0 ? `${count(worker.concurrency)} at once` : 'old settings'}
                                    </Td>
                                    <Td right muted>
                                        {worker.pid ?? '–'}
                                    </Td>
                                    <Td right muted>
                                        {worker.memory_mb === null ? '–' : `${count(worker.memory_mb)} MB`}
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
                                        <td colSpan={8} className="px-4 py-3">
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
