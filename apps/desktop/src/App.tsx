import { Activity, Gauge, Layers, ListChecks, Package, Server as ServerIcon, TriangleAlert } from 'lucide-react';
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { api, message, servers as serverStore, type Server } from './api/client';
import { ErrorNote, Spinner } from './components/ui';
import { NavigationContext, type Focus, type Screen } from './lib/navigation';
import { Batches } from './screens/Batches';
import { Dashboard } from './screens/Dashboard';
import { Failed } from './screens/Failed';
import { Jobs } from './screens/Jobs';
import { Metrics } from './screens/Metrics';
import { Queues } from './screens/Queues';
import { Servers } from './screens/Servers';

const NAV: { screen: Screen; label: string; icon: ReactNode }[] = [
    { screen: 'dashboard', label: 'Dashboard', icon: <Gauge size={16} /> },
    { screen: 'queues', label: 'Queues', icon: <Layers size={16} /> },
    { screen: 'jobs', label: 'Jobs', icon: <ListChecks size={16} /> },
    { screen: 'failed', label: 'Failed jobs', icon: <TriangleAlert size={16} /> },
    { screen: 'metrics', label: 'Metrics', icon: <Activity size={16} /> },
    { screen: 'batches', label: 'Batches', icon: <Package size={16} /> },
];

const LAST_SERVER = 'horizon.last-server';

export function App() {
    const [list, setList] = useState<Server[]>();
    const [error, setError] = useState<string>();
    const [current, setCurrent] = useState<string | null>(() => localStorage.getItem(LAST_SERVER));
    const [screen, setScreen] = useState<Screen>('dashboard');
    const [focus, setFocus] = useState<Focus>({});

    const refreshServers = () =>
        serverStore
            .list()
            .then((saved) => {
                setList(saved);
                setCurrent((id) => (saved.some((server) => server.id === id) ? id : (saved[0]?.id ?? null)));
            })
            .catch((failure) => setError(message(failure)));

    useEffect(() => {
        refreshServers();
    }, []);

    useEffect(() => {
        if (current) localStorage.setItem(LAST_SERVER, current);
    }, [current]);

    const server = list?.find((saved) => saved.id === current);
    const navigation = useMemo(
        () =>
            server
                ? {
                      api: api(server.id),
                      focus,
                      go: (next: Screen, nextFocus: Focus = {}) => {
                          setFocus(nextFocus);
                          setScreen(next);
                      },
                  }
                : null,
        [server, focus],
    );

    if (!list) return error ? <div className="p-6"><ErrorNote error={error} /></div> : <Spinner />;

    const showServers = screen === 'servers' || !server;

    return (
        <div className="flex h-full">
            <nav className="flex w-56 shrink-0 flex-col border-r border-hairline bg-surface">
                <div data-tauri-drag-region className="px-4 pt-5 pb-3">
                    <div className="text-[15px] font-semibold">Wident Horizon</div>
                    {list.length > 0 && (
                        <select
                            aria-label="Server"
                            value={current ?? ''}
                            onChange={(event) => {
                                setCurrent(event.target.value);
                                setFocus({});
                                if (screen === 'servers') setScreen('dashboard');
                            }}
                            className="mt-3 h-8 w-full rounded-md border border-hairline bg-sunk px-2 outline-none"
                        >
                            {list.map((saved) => (
                                <option key={saved.id} value={saved.id}>
                                    {saved.name}
                                </option>
                            ))}
                        </select>
                    )}
                </div>
                <ul className="flex-1 space-y-0.5 px-2">
                    {NAV.map((item) => (
                        <li key={item.screen}>
                            <button
                                type="button"
                                disabled={!server}
                                onClick={() => {
                                    setFocus({});
                                    setScreen(item.screen);
                                }}
                                className={`flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left disabled:opacity-40 ${
                                    screen === item.screen && server ? 'bg-sunk font-medium' : 'text-ink-2 hover:bg-sunk hover:text-ink'
                                }`}
                            >
                                {item.icon}
                                {item.label}
                            </button>
                        </li>
                    ))}
                </ul>
                <div className="border-t border-hairline p-2">
                    <button
                        type="button"
                        onClick={() => setScreen('servers')}
                        className={`flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-left ${showServers ? 'bg-sunk font-medium' : 'text-ink-2 hover:bg-sunk hover:text-ink'}`}
                    >
                        <ServerIcon size={16} />
                        Servers
                    </button>
                </div>
            </nav>
            <main className="min-w-0 flex-1 overflow-y-auto">
                {showServers ? (
                    <Servers
                        list={list}
                        onChange={refreshServers}
                        onOpen={(id) => {
                            setCurrent(id);
                            setScreen('dashboard');
                        }}
                    />
                ) : (
                    navigation && (
                        <NavigationContext.Provider value={navigation}>
                            {/* The key starts each screen afresh when the server changes. */}
                            <div key={`${server.id}:${screen}:${JSON.stringify(focus)}`} className="mx-auto max-w-[1400px] space-y-4 p-6">
                                {screen === 'dashboard' && <Dashboard />}
                                {screen === 'queues' && <Queues />}
                                {screen === 'jobs' && <Jobs />}
                                {screen === 'failed' && <Failed />}
                                {screen === 'metrics' && <Metrics />}
                                {screen === 'batches' && <Batches />}
                            </div>
                        </NavigationContext.Provider>
                    )
                )}
            </main>
        </div>
    );
}

