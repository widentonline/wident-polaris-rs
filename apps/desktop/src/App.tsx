import { Activity, Boxes, Gauge, Layers, ListChecks, LogOut, Package, Server as ServerIcon, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { account, api, inDesktop, message, servers as serverStore, type Server } from './api/client';
import { SIGNED_OUT } from './api/transport';
import type { Me } from './api/types/Me';
import { Brand, ErrorNote, Spinner } from './components/ui';
import { NavigationContext, ONE_APP, type Focus, type Navigation, type Screen } from './lib/navigation';
import { usePoll } from './lib/usePoll';
import { Batches } from './screens/Batches';
import { Dashboard } from './screens/Dashboard';
import { Failed } from './screens/Failed';
import { FleetScreen } from './screens/Fleet';
import { Jobs } from './screens/Jobs';
import { Login } from './screens/Login';
import { Metrics } from './screens/Metrics';
import { Queues } from './screens/Queues';
import { Servers } from './screens/Servers';

const NAV: { screen: Screen; label: string; icon: ReactNode }[] = [
    { screen: 'fleet', label: 'Applications', icon: <Boxes size={16} /> },
    { screen: 'dashboard', label: 'Dashboard', icon: <Gauge size={16} /> },
    { screen: 'queues', label: 'Queues', icon: <Layers size={16} /> },
    { screen: 'jobs', label: 'Jobs', icon: <ListChecks size={16} /> },
    { screen: 'failed', label: 'Failed jobs', icon: <TriangleAlert size={16} /> },
    { screen: 'metrics', label: 'Metrics', icon: <Activity size={16} /> },
    { screen: 'batches', label: 'Batches', icon: <Package size={16} /> },
];

const LAST_SERVER = 'polaris.last-server';
const LAST_APP = 'polaris.last-app';

export function App() {
    return inDesktop ? <DesktopApp /> : <WebApp />;
}

/** In a browser: the Polaris that served the page, once signed in. */
function WebApp() {
    const [me, setMe] = useState<Me | null>();

    useEffect(() => {
        account
            .me()
            .then(setMe)
            .catch(() => setMe(null));
        const signedOut = () => setMe(null);
        window.addEventListener(SIGNED_OUT, signedOut);

        return () => window.removeEventListener(SIGNED_OUT, signedOut);
    }, []);

    if (me === undefined) return <Spinner />;
    if (me === null) return <Login onSignedIn={setMe} />;

    return (
        <Shell
            server={null}
            footer={
                <div className="flex items-center justify-between gap-2 px-2.5 py-1.5">
                    <span className="truncate text-ink-2" title={me.email}>
                        {me.name}
                    </span>
                    <button
                        type="button"
                        className="rounded p-1.5 text-ink-2 hover:bg-sunk hover:text-ink"
                        title="Sign out"
                        aria-label="Sign out"
                        onClick={() => account.logout().finally(() => setMe(null))}
                    >
                        <LogOut size={15} />
                    </button>
                </div>
            }
        />
    );
}

/** In the desktop app: any of the Polaris instances saved in it. */
function DesktopApp() {
    const [list, setList] = useState<Server[]>();
    const [error, setError] = useState<string>();
    const [current, setCurrent] = useState<string | null>(() => localStorage.getItem(LAST_SERVER));
    const [managing, setManaging] = useState(false);

    const refresh = () =>
        serverStore
            .list()
            .then((saved) => {
                setList(saved);
                setCurrent((id) => (saved.some((server) => server.id === id) ? id : (saved[0]?.id ?? null)));
            })
            .catch((failure) => setError(message(failure)));

    useEffect(() => {
        refresh();
    }, []);
    useEffect(() => {
        if (current) localStorage.setItem(LAST_SERVER, current);
    }, [current]);

    if (!list) return error ? <div className="p-6"><ErrorNote error={error} /></div> : <Spinner />;

    const server = list.find((saved) => saved.id === current);
    const serversButton = (
        <button
            type="button"
            onClick={() => setManaging(true)}
            className={`flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left ${managing || !server ? 'bg-sunk font-medium' : 'text-ink-2 hover:bg-sunk hover:text-ink'}`}
        >
            <ServerIcon size={16} />
            Servers
        </button>
    );

    if (managing || !server) {
        return (
            <div className="flex h-full">
                <nav className="flex w-56 shrink-0 flex-col border-r border-hairline bg-surface">
                    <div data-tauri-drag-region className="px-4 pt-5 pb-3 text-[15px]">
                        <Brand />
                    </div>
                    <div className="flex-1" />
                    <div className="border-t border-hairline p-2">{serversButton}</div>
                </nav>
                <main className="min-w-0 flex-1 overflow-y-auto">
                    <Servers
                        list={list}
                        onChange={refresh}
                        onOpen={(id) => {
                            setCurrent(id);
                            setManaging(false);
                        }}
                    />
                </main>
            </div>
        );
    }

    return (
        <Shell
            key={server.id}
            server={server.id}
            header={
                list.length > 1 && (
                    <select
                        aria-label="Server"
                        value={server.id}
                        onChange={(event) => setCurrent(event.target.value)}
                        className="mt-3 h-8 w-full rounded-md border border-hairline bg-sunk px-2 outline-none"
                    >
                        {list.map((saved) => (
                            <option key={saved.id} value={saved.id}>
                                {saved.name}
                            </option>
                        ))}
                    </select>
                )
            }
            footer={serversButton}
        />
    );
}

/** One Polaris's screens, with the application picker. */
function Shell({ server, header, footer }: { server: string | null; header?: ReactNode; footer: ReactNode }) {
    const client = useMemo(() => api(server), [server]);
    const fleet = usePoll(() => client.fleet(), [client], 30_000);
    const apps = useMemo(() => fleet.data?.apps.map((app) => app.name) ?? [], [fleet.data]);
    const [app, setApp] = useState<string | null>(() => localStorage.getItem(LAST_APP));
    const [screen, setScreen] = useState<Screen>('fleet');
    const [focus, setFocus] = useState<Focus>({});

    // An application that is no longer listed falls back to all of them.
    const picked = app && (fleet.data === undefined || apps.includes(app)) ? app : null;

    useEffect(() => {
        if (picked) localStorage.setItem(LAST_APP, picked);
        else localStorage.removeItem(LAST_APP);
    }, [picked]);

    const navigation: Navigation = useMemo(
        () => ({
            api: client,
            app: picked,
            apps,
            focus,
            reloadFleet: fleet.reload,
            go: (next, nextFocus = {}, nextApp) => {
                if (nextApp !== undefined) setApp(nextApp);
                setFocus(nextFocus);
                setScreen(next);
            },
        }),
        [client, picked, apps, focus, fleet.reload],
    );

    const needsApp = ONE_APP.includes(screen) && !picked;

    return (
        <div className="flex h-full">
            <nav className="flex w-56 shrink-0 flex-col border-r border-hairline bg-surface">
                <div data-tauri-drag-region className="px-4 pt-5 pb-3">
                    <Brand className="text-[15px]" />
                    {header}
                    <select
                        aria-label="Application"
                        value={picked ?? ''}
                        onChange={(event) => {
                            setApp(event.target.value || null);
                            setFocus({});
                        }}
                        className="mt-3 h-8 w-full rounded-md border border-hairline bg-sunk px-2 outline-none"
                    >
                        <option value="">All applications</option>
                        {apps.map((name) => (
                            <option key={name} value={name}>
                                {name}
                            </option>
                        ))}
                    </select>
                </div>
                <ul className="flex-1 space-y-0.5 px-2">
                    {NAV.map((item) => (
                        <li key={item.screen}>
                            <button
                                type="button"
                                onClick={() => {
                                    setFocus({});
                                    setScreen(item.screen);
                                }}
                                className={`flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left ${
                                    screen === item.screen ? 'bg-sunk font-medium' : 'text-ink-2 hover:bg-sunk hover:text-ink'
                                }`}
                            >
                                {item.icon}
                                {item.label}
                            </button>
                        </li>
                    ))}
                </ul>
                <div className="border-t border-hairline p-2">{footer}</div>
            </nav>
            <main className="min-w-0 flex-1 overflow-y-auto">
                <NavigationContext.Provider value={navigation}>
                    {/* The key starts each screen afresh when the application or the focus changes. */}
                    <div key={`${picked}:${screen}:${JSON.stringify(focus)}`} className="mx-auto max-w-[1400px] space-y-4 p-6">
                        {(screen === 'fleet' || needsApp) && <FleetScreen fleet={fleet} pick={needsApp ? screen : undefined} />}
                        {screen === 'dashboard' && picked && <Dashboard app={picked} />}
                        {screen === 'queues' && picked && <Queues app={picked} />}
                        {screen === 'jobs' && <Jobs />}
                        {screen === 'failed' && <Failed />}
                        {screen === 'metrics' && <Metrics />}
                        {screen === 'batches' && <Batches />}
                    </div>
                </NavigationContext.Provider>
            </main>
        </div>
    );
}
