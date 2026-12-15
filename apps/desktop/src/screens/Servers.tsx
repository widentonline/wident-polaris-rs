import { CheckCircle2, Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';

import { message, servers, type Server } from '../api/client';
import { Button, Card, ErrorNote, Title } from '../components/ui';
import { count } from '../lib/format';
import { useConfirm } from '../lib/useConfirm';

type Draft = { id?: string; name: string; url: string; token: string };

const blank: Draft = { name: '', url: '', token: '' };

function Input({ label, hint, ...props }: { label: string; hint?: string } & React.InputHTMLAttributes<HTMLInputElement>) {
    return (
        <label className="block">
            <span className="mb-1 block font-medium">{label}</span>
            <input {...props} spellCheck={false} autoCorrect="off" className="h-8 w-full rounded-md border border-hairline bg-surface px-2.5 outline-none focus:border-accent" />
            {hint && <span className="mt-1 block text-ink-2">{hint}</span>}
        </label>
    );
}

export function Servers({ list, onChange, onOpen }: { list: Server[]; onChange: () => void; onOpen: (id: string) => void }) {
    const [draft, setDraft] = useState<Draft | null>(list.length === 0 ? blank : null);
    const [error, setError] = useState<string>();
    const [checked, setChecked] = useState<string>();
    const [busy, setBusy] = useState(false);
    const { dialog, ask } = useConfirm();

    const edit = (next: Draft | null) => {
        setDraft(next);
        setError(undefined);
        setChecked(undefined);
    };

    const check = () => {
        if (!draft) return;
        setBusy(true);
        setError(undefined);
        servers
            .check(draft.url, draft.token)
            .then((fleet) => setChecked(`It answers: ${count(fleet.apps.length)} application(s), ${count(fleet.throughput.reduce((sum, minute) => sum + minute, 0))} attempts in the last hour.`))
            .catch((failure) => setError(message(failure)))
            .finally(() => setBusy(false));
    };

    const save = () => {
        if (!draft) return;
        if (!draft.name.trim()) return setError('Give the server a name.');
        if (!draft.id && !draft.token.trim()) return setError('Paste a token from `wident-polaris token:create`.');
        setBusy(true);
        servers
            .save({ id: draft.id, name: draft.name, url: draft.url, token: draft.token || undefined })
            .then((saved) => {
                edit(null);
                onChange();
                onOpen(saved.id);
            })
            .catch((failure) => setError(message(failure)))
            .finally(() => setBusy(false));
    };

    return (
        <div className="mx-auto max-w-3xl space-y-4 p-6">
            {dialog}
            <Title
                actions={
                    !draft && (
                        <Button tone="primary" onClick={() => edit(blank)}>
                            <Plus size={14} /> Add a server
                        </Button>
                    )
                }
            >
                Servers
            </Title>
            {list.length > 0 && (
                <Card>
                    <ul>
                        {list.map((server) => (
                            <li key={server.id} className="flex items-center justify-between gap-3 border-b border-hairline px-4 py-3 last:border-0">
                                <button type="button" className="min-w-0 text-left" onClick={() => onOpen(server.id)}>
                                    <div className="font-medium">{server.name}</div>
                                    <div className="truncate text-ink-2">{server.url}</div>
                                </button>
                                <div className="flex shrink-0 gap-2">
                                    <Button onClick={() => edit({ id: server.id, name: server.name, url: server.url, token: '' })}>
                                        <Pencil size={14} /> Edit
                                    </Button>
                                    <Button
                                        tone="danger"
                                        onClick={() =>
                                            ask({ title: `Remove ${server.name}?`, body: 'This app forgets the server and its token. Polaris itself keeps running.', confirm: 'Remove' }, () =>
                                                servers
                                                    .delete(server.id)
                                                    .then(onChange)
                                                    .catch((failure) => setError(message(failure))),
                                            )
                                        }
                                    >
                                        <Trash2 size={14} /> Remove
                                    </Button>
                                </div>
                            </li>
                        ))}
                    </ul>
                </Card>
            )}
            {draft && (
                <Card title={draft.id ? `Edit ${draft.name}` : 'Add a server'}>
                    <form
                        className="space-y-4 p-4"
                        onSubmit={(event) => {
                            event.preventDefault();
                            save();
                        }}
                    >
                        <Input label="Name" value={draft.name} onChange={(event) => setDraft({ ...draft, name: event.target.value })} placeholder="Production" autoFocus />
                        <Input
                            label="API address"
                            value={draft.url}
                            onChange={(event) => setDraft({ ...draft, url: event.target.value })}
                            placeholder="http://10.0.0.5:8090"
                            hint="Where Polaris answers on the server, as its dashboard opens in a browser."
                        />
                        <Input
                            label="Token"
                            type="password"
                            value={draft.token}
                            onChange={(event) => setDraft({ ...draft, token: event.target.value })}
                            placeholder={draft.id ? 'Leave empty to keep the saved token' : 'From wident-polaris token:create'}
                            hint="Kept in the system keychain, never in a file."
                        />
                        <ErrorNote error={error} />
                        {checked && (
                            <div className="flex items-center gap-2 text-good-ink">
                                <CheckCircle2 size={16} /> {checked}
                            </div>
                        )}
                        <div className="flex gap-2">
                            <button type="submit" disabled={busy} className="inline-flex h-8 items-center rounded-md bg-accent px-3 font-medium text-white hover:opacity-90 disabled:opacity-50">
                                Save
                            </button>
                            <Button onClick={check} disabled={busy || !draft.url || !draft.token}>
                                Test the connection
                            </Button>
                            {list.length > 0 && <Button onClick={() => edit(null)}>Cancel</Button>}
                        </div>
                    </form>
                </Card>
            )}
        </div>
    );
}
