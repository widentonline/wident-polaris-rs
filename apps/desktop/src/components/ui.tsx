import { AlertTriangle, CheckCircle2, CircleDashed, Loader2, RotateCw, Search, X, XCircle } from 'lucide-react';
import type { ReactNode } from 'react';

import type { Health } from '../api/types/Health';
import type { Outcome } from '../api/types/Outcome';
import type { Runtime } from '../api/types/Runtime';
import type { WorkerState } from '../api/types/WorkerState';

export function Card({ title, actions, children, className = '' }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
    return (
        <section className={`rounded-lg border border-hairline bg-surface ${className}`}>
            {(title || actions) && (
                <header className="flex items-center justify-between gap-3 border-b border-hairline px-4 py-2.5">
                    <h2 className="text-[13px] font-semibold">{title}</h2>
                    <div className="flex items-center gap-2">{actions}</div>
                </header>
            )}
            {children}
        </section>
    );
}

/** A headline number: the value leads, the label follows. */
export function Stat({ label, value, hint, tone }: { label: string; value: string; hint?: ReactNode; tone?: 'critical' | 'warning' }) {
    return (
        <div className="rounded-lg border border-hairline bg-surface px-4 py-3">
            <div className="text-ink-2">{label}</div>
            <div className="mt-1 flex items-center gap-2 text-2xl font-semibold">
                {tone === 'critical' && <XCircle size={18} className="text-critical" aria-label="needs attention" />}
                {tone === 'warning' && <AlertTriangle size={18} className="text-warning" aria-label="worth a look" />}
                {value}
            </div>
            {hint && <div className="mt-0.5 text-ink-2">{hint}</div>}
        </div>
    );
}

export function SearchBox({ value, onChange, placeholder }: { value: string; onChange: (value: string) => void; placeholder: string }) {
    return (
        <label className="flex h-8 min-w-64 items-center gap-2 rounded-md border border-hairline bg-surface px-2.5 focus-within:border-accent">
            <Search size={14} className="text-ink-2" />
            <input
                value={value}
                onChange={(event) => onChange(event.target.value)}
                placeholder={placeholder}
                className="w-full bg-transparent outline-none placeholder:text-ink-2"
                spellCheck={false}
                autoCorrect="off"
            />
            {value && (
                <button type="button" onClick={() => onChange('')} className="text-ink-2 hover:text-ink" aria-label="Clear the search">
                    <X size={14} />
                </button>
            )}
        </label>
    );
}

export function Select<T extends string | number>({ value, onChange, options, label }: { value: T; onChange: (value: T) => void; options: [T, string][]; label: string }) {
    return (
        <select
            aria-label={label}
            value={value}
            onChange={(event) => {
                const picked = options.find(([option]) => String(option) === event.target.value);
                if (picked) onChange(picked[0]);
            }}
            className="h-8 rounded-md border border-hairline bg-surface px-2 outline-none focus:border-accent"
        >
            {options.map(([option, text]) => (
                <option key={String(option)} value={String(option)}>
                    {text}
                </option>
            ))}
        </select>
    );
}

/** A job's tag: a button that finds the jobs carrying it, or a plain chip. */
export function Tag({ tag, onPick }: { tag: string; onPick?: (tag: string) => void }) {
    const style = 'inline-flex max-w-full items-center truncate rounded border border-hairline bg-sunk px-1.5 text-xs text-ink-2';

    return onPick ? (
        <button
            type="button"
            title={`Find the jobs tagged ${tag}`}
            className={`${style} hover:border-accent hover:text-accent`}
            onClick={(event) => {
                event.stopPropagation();
                onPick(tag);
            }}
        >
            {tag}
        </button>
    ) : (
        <span className={style}>{tag}</span>
    );
}

export function Button({ children, onClick, tone = 'plain', disabled, title }: { children: ReactNode; onClick: () => void; tone?: 'plain' | 'primary' | 'danger'; disabled?: boolean; title?: string }) {
    const tones = {
        plain: 'border-hairline bg-surface hover:bg-sunk',
        primary: 'border-transparent bg-accent text-white hover:opacity-90',
        danger: 'border-hairline bg-surface text-critical hover:bg-sunk',
    };

    return (
        <button
            type="button"
            title={title}
            disabled={disabled}
            onClick={onClick}
            className={`inline-flex h-8 items-center gap-1.5 rounded-md border px-3 font-medium disabled:opacity-50 ${tones[tone]}`}
        >
            {children}
        </button>
    );
}

export function Refresh({ loading, onClick }: { loading: boolean; onClick: () => void }) {
    return (
        <button type="button" onClick={onClick} className="text-ink-2 hover:text-ink" aria-label="Refresh now" title="Refresh now">
            <RotateCw size={14} className={loading ? 'animate-spin' : ''} />
        </button>
    );
}

export function ErrorNote({ error }: { error?: string }) {
    if (!error) return null;

    return (
        <div role="alert" className="flex items-start gap-2 rounded-md border border-critical/40 bg-critical/10 px-3 py-2">
            <XCircle size={16} className="mt-px shrink-0 text-critical" />
            <span className="selectable">{error}</span>
        </div>
    );
}

export function Empty({ children }: { children: ReactNode }) {
    return <div className="px-4 py-10 text-center text-ink-2">{children}</div>;
}

export function Spinner() {
    return (
        <div className="flex justify-center py-10 text-ink-2">
            <Loader2 size={18} className="animate-spin" />
        </div>
    );
}

const OUTCOMES: Record<Outcome, { label: string; tone: 'good' | 'warning' | 'critical' | 'neutral' }> = {
    succeeded: { label: 'Succeeded', tone: 'good' },
    released: { label: 'Released', tone: 'neutral' },
    deleted: { label: 'Deleted', tone: 'neutral' },
    debounced: { label: 'Debounced', tone: 'neutral' },
    missing_models: { label: 'Missing models', tone: 'neutral' },
    retrying: { label: 'Retrying', tone: 'warning' },
    failed: { label: 'Failed', tone: 'critical' },
};

/** An outcome as icon and word together: the color never carries it alone. */
export function OutcomeBadge({ outcome }: { outcome: Outcome }) {
    const { label, tone } = OUTCOMES[outcome] ?? { label: outcome, tone: 'neutral' };
    const icon = {
        good: <CheckCircle2 size={14} className="text-good" />,
        warning: <AlertTriangle size={14} className="text-warning" />,
        critical: <XCircle size={14} className="text-critical" />,
        neutral: <CircleDashed size={14} className="text-ink-2" />,
    }[tone];

    return (
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
            {icon}
            {label}
        </span>
    );
}

export const OUTCOME_OPTIONS: [string, string][] = [
    ['', 'Any outcome'],
    ['errors', 'Errors only'],
    ...Object.entries(OUTCOMES).map(([value, { label }]) => [value, label] as [string, string]),
];

export const HOURS_OPTIONS: [number, string][] = [
    [1, 'Last hour'],
    [6, 'Last 6 hours'],
    [24, 'Last 24 hours'],
    [72, 'Last 3 days'],
    [168, 'Last 7 days'],
];

export function Pager({ page, last, total, onPage }: { page: number; last: number; total: number; onPage: (page: number) => void }) {
    if (total === 0) return null;

    return (
        <footer className="flex items-center justify-between border-t border-hairline px-4 py-2 text-ink-2">
            <span className="tabular">
                Page {page} of {Math.max(last, 1)} · {total.toLocaleString()} in all
            </span>
            <div className="flex gap-2">
                <Button onClick={() => onPage(page - 1)} disabled={page <= 1}>
                    Previous
                </Button>
                <Button onClick={() => onPage(page + 1)} disabled={page >= last}>
                    Next
                </Button>
            </div>
        </footer>
    );
}

/** A panel over the right side of the window, for one record's details. */
export function Drawer({ title, onClose, children }: { title: ReactNode; onClose: () => void; children: ReactNode }) {
    return (
        <div className="fixed inset-0 z-20 flex justify-end bg-black/30" onClick={onClose} onKeyDown={(event) => event.key === 'Escape' && onClose()}>
            <aside
                className="flex h-full w-[min(720px,90vw)] flex-col border-l border-hairline bg-surface shadow-2xl"
                onClick={(event) => event.stopPropagation()}
                role="dialog"
                aria-modal="true"
            >
                <header className="flex items-center justify-between gap-3 border-b border-hairline px-5 py-3">
                    <h2 className="truncate text-[15px] font-semibold">{title}</h2>
                    <button type="button" onClick={onClose} className="text-ink-2 hover:text-ink" aria-label="Close" autoFocus>
                        <X size={18} />
                    </button>
                </header>
                <div className="flex-1 overflow-y-auto px-5 py-4">{children}</div>
            </aside>
        </div>
    );
}

/** A question over the whole window, answered by a button or by Escape and Enter. */
export function ConfirmDialog({
    title,
    body,
    confirm,
    tone = 'danger',
    onConfirm,
    onCancel,
}: {
    title: string;
    body?: ReactNode;
    confirm: string;
    tone?: 'primary' | 'danger';
    onConfirm: () => void;
    onCancel: () => void;
}) {
    const tones = {
        primary: 'bg-accent text-white hover:opacity-90',
        danger: 'bg-critical text-white hover:opacity-90',
    };

    return (
        <div
            className="fixed inset-0 z-30 flex items-center justify-center bg-black/30 p-4"
            onClick={onCancel}
            onKeyDown={(event) => {
                if (event.key === 'Escape') onCancel();
            }}
        >
            <div
                className="w-[min(440px,100%)] rounded-lg border border-hairline bg-surface p-5 shadow-2xl"
                onClick={(event) => event.stopPropagation()}
                role="alertdialog"
                aria-modal="true"
                aria-labelledby="confirm-title"
            >
                <h2 id="confirm-title" className="text-[15px] font-semibold">
                    {title}
                </h2>
                {body && <div className="mt-2 text-ink-2">{body}</div>}
                <div className="mt-5 flex justify-end gap-2">
                    <Button onClick={onCancel}>Cancel</Button>
                    <button type="button" autoFocus onClick={onConfirm} className={`inline-flex h-8 items-center gap-1.5 rounded-md px-3 font-medium ${tones[tone]}`}>
                        {confirm}
                    </button>
                </div>
            </div>
        </div>
    );
}

export function Field({ label, children }: { label: string; children: ReactNode }) {
    return (
        <div className="grid grid-cols-[140px_1fr] gap-3 py-1.5">
            <dt className="text-ink-2">{label}</dt>
            <dd className="selectable min-w-0 break-words">{children}</dd>
        </div>
    );
}

export function Code({ children }: { children: string }) {
    return <pre className="selectable max-h-96 overflow-auto rounded-md bg-sunk p-3 font-mono text-[12px] leading-relaxed whitespace-pre-wrap">{children}</pre>;
}

/** A job's class with its module path muted. */
export function JobName({ name }: { name: string }) {
    const parts = name.split(/(::|\\)/);
    const short = parts.pop() ?? name;

    return (
        <span className="truncate" title={name}>
            <span className="text-ink-2">{parts.join('')}</span>
            <span className="font-medium">{short}</span>
        </span>
    );
}

export function Title({ children, actions }: { children: ReactNode; actions?: ReactNode }) {
    return (
        <div className="flex flex-wrap items-center justify-between gap-3">
            <h1 className="text-xl font-semibold">{children}</h1>
            <div className="flex flex-wrap items-center gap-2">{actions}</div>
        </div>
    );
}

/** A table's head cell. */
export function Th({ children, right, className = '' }: { children?: ReactNode; right?: boolean; className?: string }) {
    return <th className={`px-4 py-2 font-normal text-ink-2 ${right ? 'text-right' : 'text-left'} ${className}`}>{children}</th>;
}

export function Td({ children, right, muted, className = '' }: { children?: ReactNode; right?: boolean; muted?: boolean; className?: string }) {
    return <td className={`px-4 py-2 ${right ? 'tabular text-right' : ''} ${muted ? 'text-ink-2' : ''} ${className}`}>{children}</td>;
}

/** An application's health, as icon and word. */
export function HealthBadge({ health }: { health: Health }) {
    const looks = {
        healthy: { icon: <CheckCircle2 size={13} className="text-good" />, label: 'Healthy', ring: 'border-good/40 bg-good/10' },
        degraded: { icon: <AlertTriangle size={13} className="text-warning" />, label: 'Needs a look', ring: 'border-warning/50 bg-warning/10' },
        down: { icon: <XCircle size={13} className="text-critical" />, label: 'Down', ring: 'border-critical/50 bg-critical/10' },
    }[health];

    return (
        <span className={`inline-flex items-center gap-1 rounded-full border px-2 py-px text-[11px] font-medium whitespace-nowrap ${looks.ring}`}>
            {looks.icon}
            {looks.label}
        </span>
    );
}

/** What Polaris is doing with a worker, as icon and word. */
/** What an application is written in: Laravel Rust or Laravel on PHP. */
export function RuntimeBadge({ runtime }: { runtime: Runtime }) {
    return (
        <span className="rounded border border-hairline px-1.5 py-px font-mono text-[11px] leading-4 text-ink-2">
            {runtime === 'rust' ? 'Rust' : 'PHP'}
        </span>
    );
}

export function WorkerBadge({ state }: { state: WorkerState }) {
    const looks = {
        running: { icon: <CheckCircle2 size={13} className="text-good" />, label: 'Running' },
        stopping: { icon: <Loader2 size={13} className="animate-spin text-ink-2" />, label: 'Finishing its jobs' },
        backoff: { icon: <AlertTriangle size={13} className="text-warning" />, label: 'Restarting' },
        stopped: { icon: <CircleDashed size={13} className="text-ink-2" />, label: 'Stopped' },
    }[state];

    return (
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
            {looks.icon}
            {looks.label}
        </span>
    );
}

/** On screens that span applications: which one, or all of them. */
export function AppFilter({ value, onChange, apps }: { value: string; onChange: (value: string) => void; apps: string[] }) {
    return <Select label="Application" value={value} onChange={onChange} options={[['', 'All applications'], ...apps.map((name): [string, string] => [name, name])]} />;
}

/** The Polaris star and the product's name. */
export function Brand({ size = 22, className = '' }: { size?: number; className?: string }) {
    return (
        <span className={`inline-flex items-center gap-2 font-semibold ${className}`}>
            <img src="/polaris.svg" width={size} height={size} alt="" className="shrink-0 rounded-[22%]" />
            Wident Polaris
        </span>
    );
}
