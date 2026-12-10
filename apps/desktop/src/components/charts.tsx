import { useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import type { QueuePoint } from '../api/types/QueuePoint';
import { clock, count } from '../lib/format';

/** The element's width, kept current as the window resizes. */
function useWidth<T extends HTMLElement>(): [React.RefObject<T | null>, number] {
    const ref = useRef<T>(null);
    const [width, setWidth] = useState(0);

    useLayoutEffect(() => {
        if (!ref.current) return;
        const observer = new ResizeObserver(([entry]) => setWidth(entry.contentRect.width));
        observer.observe(ref.current);

        return () => observer.disconnect();
    }, []);

    return [ref, width];
}

/** Round axis steps that cover `max` in about `count` ticks. */
function ticks(max: number, wanted = 4): number[] {
    if (max <= 0) return [0, 1];
    const raw = max / wanted;
    const magnitude = 10 ** Math.floor(Math.log10(raw));
    const step = [1, 2, 5, 10].map((factor) => factor * magnitude).find((candidate) => candidate >= raw) ?? raw;
    const steps: number[] = [];
    for (let value = 0; value <= max + step * 0.001; value += step) steps.push(value);
    if (steps[steps.length - 1] < max) steps.push(steps[steps.length - 1] + step);

    return steps.map((value) => Math.round(value));
}

/** A column with its data end rounded and its foot square on the baseline. */
function column(x: number, y: number, width: number, height: number): string {
    const r = Math.min(4, width / 2, height);

    return `M${x},${y + height}V${y + r}Q${x},${y} ${x + r},${y}H${x + width - r}Q${x + width},${y} ${x + width},${y + r}V${y + height}Z`;
}

/** A tooltip's content and where it points: `below` hangs it under the point, inside the plot. */
type Tip = { x: number; y: number; body: ReactNode; below?: boolean } | null;

function Tooltip({ tip, width }: { tip: Tip; width: number }) {
    if (!tip) return null;
    const left = Math.min(Math.max(tip.x, 70), width - 70);

    return (
        <div
            className={`pointer-events-none absolute z-10 -translate-x-1/2 rounded-md border border-hairline bg-surface px-2.5 py-1.5 whitespace-nowrap shadow-lg ${tip.below ? '' : '-translate-y-full'}`}
            style={{ left, top: tip.below ? tip.y : tip.y - 8 }}
        >
            {tip.body}
        </div>
    );
}

/** A switch between the figure and the same numbers as a table. */
function Figure({ title, table, children }: { title: ReactNode; table: ReactNode; children: ReactNode }) {
    const [asTable, setAsTable] = useState(false);

    return (
        <figure className="m-0">
            <figcaption className="mb-2 flex items-center justify-between text-ink-2">
                <span>{title}</span>
                <button type="button" className="text-ink-2 underline-offset-2 hover:text-ink hover:underline" onClick={() => setAsTable(!asTable)}>
                    {asTable ? 'Show chart' : 'Show table'}
                </button>
            </figcaption>
            {asTable ? <div className="max-h-56 overflow-y-auto">{table}</div> : children}
        </figure>
    );
}

const PAD = { top: 8, right: 8, bottom: 22, left: 36 };

/** Attempts per minute over the last hour: one column a minute, the newest on the right. */
export function ThroughputChart({ minutes, now }: { minutes: number[]; now: number }) {
    const [ref, width] = useWidth<HTMLDivElement>();
    const [tip, setTip] = useState<Tip>(null);
    const height = 150;
    const max = Math.max(...minutes, 0);
    const scale = ticks(max);
    const top = scale[scale.length - 1];
    const plotWidth = Math.max(width - PAD.left - PAD.right, 0);
    const plotHeight = height - PAD.top - PAD.bottom;
    const slot = plotWidth / Math.max(minutes.length, 1);
    const y = (value: number) => PAD.top + plotHeight - (value / top) * plotHeight;
    const minuteLabel = (index: number) => {
        const ago = minutes.length - 1 - index;

        return ago === 0 ? 'This minute' : `${ago} min ago (${clock(now - ago * 60)})`;
    };

    const table = (
        <table className="tabular w-full">
            <thead className="text-left text-ink-2">
                <tr>
                    <th className="py-1 font-normal">Minute</th>
                    <th className="py-1 text-right font-normal">Attempts</th>
                </tr>
            </thead>
            <tbody>
                {minutes
                    .map((value, index) => ({ value, index }))
                    .reverse()
                    .map(({ value, index }) => (
                        <tr key={index} className="border-t border-hairline">
                            <td className="py-1">{minuteLabel(index)}</td>
                            <td className="py-1 text-right">{count(value)}</td>
                        </tr>
                    ))}
            </tbody>
        </table>
    );

    return (
        <Figure title="Attempts per minute, last hour" table={table}>
            <div ref={ref} className="relative" onPointerLeave={() => setTip(null)}>
                {width > 0 && (
                    <svg width={width} height={height} role="img" aria-label={`Attempts per minute over the last hour, at most ${max} in one minute`}>
                        {scale.map((value) => (
                            <g key={value}>
                                <line x1={PAD.left} x2={width - PAD.right} y1={y(value)} y2={y(value)} stroke={value === 0 ? 'var(--axis)' : 'var(--grid)'} />
                                <text x={PAD.left - 6} y={y(value)} dy="0.32em" textAnchor="end" className="tabular" fill="var(--ink-2)" fontSize={11}>
                                    {count(value)}
                                </text>
                            </g>
                        ))}
                        {minutes.map((value, index) => {
                            const x = PAD.left + index * slot;
                            const barWidth = Math.max(slot - 2, 1);
                            const active = tip !== null && tip.x === x + slot / 2;

                            return (
                                <g key={index}>
                                    {value > 0 && (
                                        <path d={column(x + 1, y(value), barWidth, y(0) - y(value))} fill="var(--series-1)" opacity={tip && !active ? 0.55 : 1} />
                                    )}
                                    <rect
                                        x={x}
                                        y={PAD.top}
                                        width={slot}
                                        height={plotHeight}
                                        fill="transparent"
                                        tabIndex={-1}
                                        onPointerMove={() =>
                                            setTip({
                                                x: x + slot / 2,
                                                y: Math.min(y(value), y(0) - 4),
                                                body: (
                                                    <>
                                                        <strong className="tabular">{count(value)}</strong> <span className="text-ink-2">attempts</span>
                                                        <div className="text-ink-2">{minuteLabel(index)}</div>
                                                    </>
                                                ),
                                            })
                                        }
                                    />
                                </g>
                            );
                        })}
                        {[
                            [0, '60 min ago', 'start'],
                            [Math.floor(minutes.length / 2), '30 min ago', 'middle'],
                            [minutes.length - 1, 'now', 'end'],
                        ].map(([index, text, anchor]) => (
                            <text
                                key={String(text)}
                                x={PAD.left + (Number(index) + (anchor === 'start' ? 0 : anchor === 'end' ? 1 : 0.5)) * slot}
                                y={height - 6}
                                textAnchor={anchor as 'start' | 'middle' | 'end'}
                                fill="var(--ink-2)"
                                fontSize={11}
                            >
                                {text}
                            </text>
                        ))}
                    </svg>
                )}
                <Tooltip tip={tip} width={width} />
            </div>
        </Figure>
    );
}

const SERIES = [
    { key: 'pending', label: 'Pending', color: 'var(--series-1)' },
    { key: 'delayed', label: 'Delayed', color: 'var(--series-2)' },
    { key: 'reserved', label: 'Reserved', color: 'var(--series-3)' },
] as const;

/** A queue's sizes over time, from the minute snapshots: three lines on one axis. */
export function QueueHistoryChart({ points }: { points: QueuePoint[] }) {
    const [ref, width] = useWidth<HTMLDivElement>();
    const [hover, setHover] = useState<number | null>(null);
    const height = 220;
    const pad = { ...PAD, right: 72 };
    const plotWidth = Math.max(width - pad.left - pad.right, 0);
    const plotHeight = height - pad.top - pad.bottom;
    const max = Math.max(0, ...points.flatMap((point) => SERIES.map((series) => point[series.key])));
    const scale = ticks(max);
    const top = scale[scale.length - 1];
    const first = points[0]?.taken_at ?? 0;
    const last = points[points.length - 1]?.taken_at ?? 1;
    const span = Math.max(last - first, 1);
    const x = (time: number) => pad.left + ((time - first) / span) * plotWidth;
    const y = (value: number) => pad.top + plotHeight - (value / top) * plotHeight;

    const lines = useMemo(
        () =>
            SERIES.map((series) => ({
                ...series,
                d: points.map((point, index) => `${index === 0 ? 'M' : 'L'}${x(point.taken_at).toFixed(1)},${y(point[series.key]).toFixed(1)}`).join(''),
            })),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [points, width, top],
    );

    // Direct labels at the right edge, pushed apart so they never sit on each other.
    const labels = useMemo(() => {
        if (points.length === 0) return [];
        const end = points[points.length - 1];
        const placed = SERIES.map((series) => ({ ...series, at: y(end[series.key]) })).sort((a, b) => a.at - b.at);
        for (let index = 1; index < placed.length; index++) {
            placed[index].at = Math.max(placed[index].at, placed[index - 1].at + 13);
        }
        // Lines that end together at the bottom would push their labels off the plot: lift them.
        const overflow = placed[placed.length - 1].at - (pad.top + plotHeight);
        if (overflow > 0) placed.forEach((label) => (label.at -= overflow));

        return placed;
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [points, width, top]);

    const nearest = (pointerX: number) => {
        let best = 0;
        points.forEach((point, index) => {
            if (Math.abs(x(point.taken_at) - pointerX) < Math.abs(x(points[best].taken_at) - pointerX)) best = index;
        });

        return best;
    };

    const active = hover !== null ? points[hover] : undefined;

    const table = (
        <table className="tabular w-full">
            <thead className="text-left text-ink-2">
                <tr>
                    <th className="py-1 font-normal">Taken at</th>
                    {SERIES.map((series) => (
                        <th key={series.key} className="py-1 text-right font-normal">
                            {series.label}
                        </th>
                    ))}
                </tr>
            </thead>
            <tbody>
                {[...points].reverse().map((point) => (
                    <tr key={point.taken_at} className="border-t border-hairline">
                        <td className="py-1">{clock(point.taken_at)}</td>
                        {SERIES.map((series) => (
                            <td key={series.key} className="py-1 text-right">
                                {count(point[series.key])}
                            </td>
                        ))}
                    </tr>
                ))}
            </tbody>
        </table>
    );

    return (
        <Figure
            title={
                <span className="flex items-center gap-4">
                    <span>Jobs in the queue</span>
                    {SERIES.map((series) => (
                        <span key={series.key} className="inline-flex items-center gap-1.5">
                            <span className="inline-block h-0.5 w-3 rounded" style={{ background: series.color }} />
                            {series.label}
                        </span>
                    ))}
                </span>
            }
            table={table}
        >
            <div ref={ref} className="relative">
                {width > 0 && points.length > 1 && (
                    <svg
                        width={width}
                        height={height}
                        role="img"
                        aria-label={`Pending, delayed and reserved jobs over time, at most ${max}`}
                        onPointerMove={(event) => setHover(nearest(event.clientX - event.currentTarget.getBoundingClientRect().left))}
                        onPointerLeave={() => setHover(null)}
                    >
                        {scale.map((value) => (
                            <g key={value}>
                                <line x1={pad.left} x2={pad.left + plotWidth} y1={y(value)} y2={y(value)} stroke={value === 0 ? 'var(--axis)' : 'var(--grid)'} />
                                <text x={pad.left - 6} y={y(value)} dy="0.32em" textAnchor="end" className="tabular" fill="var(--ink-2)" fontSize={11}>
                                    {count(value)}
                                </text>
                            </g>
                        ))}
                        <text x={pad.left} y={height - 6} fill="var(--ink-2)" fontSize={11}>
                            {clock(first)}
                        </text>
                        <text x={pad.left + plotWidth} y={height - 6} textAnchor="end" fill="var(--ink-2)" fontSize={11}>
                            {clock(last)}
                        </text>
                        {active && <line x1={x(active.taken_at)} x2={x(active.taken_at)} y1={pad.top} y2={pad.top + plotHeight} stroke="var(--axis)" />}
                        {lines.map((line) => (
                            <path key={line.key} d={line.d} fill="none" stroke={line.color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" />
                        ))}
                        {active &&
                            SERIES.map((series) => (
                                <circle key={series.key} cx={x(active.taken_at)} cy={y(active[series.key])} r={4} fill={series.color} stroke="var(--surface)" strokeWidth={2} />
                            ))}
                        {labels.map((label) => (
                            <text key={label.key} x={pad.left + plotWidth + 8} y={label.at} dy="0.32em" fill="var(--ink)" fontSize={11}>
                                {label.label}
                            </text>
                        ))}
                    </svg>
                )}
                {width > 0 && points.length <= 1 && (
                    <div className="py-10 text-center text-ink-2">
                        No history yet: the schedule takes one snapshot a minute, with <code>horizon:snapshot</code>.
                    </div>
                )}
                {active && (
                    <Tooltip
                        width={width}
                        tip={{
                            x: x(active.taken_at),
                            y: pad.top + 4,
                            below: true,
                            body: (
                                <div className="tabular">
                                    <div className="mb-1 text-ink-2">{clock(active.taken_at)}</div>
                                    {SERIES.map((series) => (
                                        <div key={series.key} className="flex items-center gap-2">
                                            <span className="inline-block h-0.5 w-3 rounded" style={{ background: series.color }} />
                                            <strong>{count(active[series.key])}</strong>
                                            <span className="text-ink-2">{series.label.toLowerCase()}</span>
                                        </div>
                                    ))}
                                </div>
                            ),
                        }}
                    />
                )}
            </div>
        </Figure>
    );
}

/** A small bar of one share, for tables: errors of runs, say. */
export function ShareBar({ part, whole }: { part: number; whole: number }) {
    const share = whole === 0 ? 0 : part / whole;

    return (
        <span className="inline-block h-1.5 w-16 overflow-hidden rounded-full bg-sunk align-middle" aria-hidden>
            <span className="block h-full rounded-full bg-critical" style={{ width: `${Math.max(share * 100, part > 0 ? 4 : 0)}%` }} />
        </span>
    );
}
