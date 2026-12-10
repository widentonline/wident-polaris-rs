import { LogIn } from 'lucide-react';
import { useState, type FormEvent } from 'react';

import { account, message } from '../api/client';
import type { Me } from '../api/types/Me';
import { Brand } from '../components/ui';

/** Signing in to the Polaris that serves the page, with a user made by `user:create`. */
export function Login({ onSignedIn }: { onSignedIn: (me: Me) => void }) {
    const [email, setEmail] = useState('');
    const [password, setPassword] = useState('');
    const [remember, setRemember] = useState(true);
    const [error, setError] = useState<string>();
    const [busy, setBusy] = useState(false);

    const submit = (event: FormEvent) => {
        event.preventDefault();
        setBusy(true);
        setError(undefined);
        account
            .login(email, password, remember)
            .then(onSignedIn)
            .catch((failure) => setError(message(failure)))
            .finally(() => setBusy(false));
    };

    return (
        <div className="flex h-full items-center justify-center p-6">
            <form onSubmit={submit} className="w-full max-w-sm space-y-4 rounded-lg border border-hairline bg-surface p-6">
                <div>
                    <h1 className="text-lg">
                        <Brand size={30} />
                    </h1>
                    <p className="text-ink-2">Sign in to see every application's queues.</p>
                </div>
                <label className="block space-y-1">
                    <span>Email</span>
                    <input
                        type="email"
                        autoComplete="username"
                        required
                        autoFocus
                        value={email}
                        onChange={(event) => setEmail(event.target.value)}
                        className="h-9 w-full rounded-md border border-hairline bg-sunk px-2.5 outline-none focus:border-accent"
                    />
                </label>
                <label className="block space-y-1">
                    <span>Password</span>
                    <input
                        type="password"
                        autoComplete="current-password"
                        required
                        value={password}
                        onChange={(event) => setPassword(event.target.value)}
                        className="h-9 w-full rounded-md border border-hairline bg-sunk px-2.5 outline-none focus:border-accent"
                    />
                </label>
                <label className="flex items-center gap-2">
                    <input type="checkbox" checked={remember} onChange={(event) => setRemember(event.target.checked)} />
                    Keep me signed in on this device
                </label>
                {error && (
                    <p role="alert" className="rounded-md border border-critical/40 bg-critical/10 px-3 py-2">
                        {error}
                    </p>
                )}
                <button
                    type="submit"
                    disabled={busy}
                    className="inline-flex h-9 w-full items-center justify-center gap-2 rounded-md bg-accent font-medium text-white hover:opacity-90 disabled:opacity-60"
                >
                    <LogIn size={15} /> {busy ? 'Signing in…' : 'Sign in'}
                </button>
                <p className="text-[12px] text-ink-2">
                    No account? On the server, run <code>wident-polaris user:create you@example.com</code>.
                </p>
            </form>
        </div>
    );
}
