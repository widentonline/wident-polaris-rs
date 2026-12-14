import { createContext, useContext } from 'react';

import type { Api } from '../api/client';

export type Screen = 'fleet' | 'dashboard' | 'queues' | 'jobs' | 'failed' | 'metrics' | 'batches' | 'servers';

/** The screens that show one application, and need one picked. */
export const ONE_APP: Screen[] = ['dashboard', 'queues'];

/** Where a screen opens, when another screen sends the user there. */
export type Focus = {
    connection?: string;
    queue?: string;
    search?: string;
    outcome?: string;
    tag?: string;
};

export type Navigation = {
    api: Api;
    /** The application picked, or `null` for all of them. */
    app: string | null;
    apps: string[];
    go: (screen: Screen, focus?: Focus, app?: string | null) => void;
    focus: Focus;
    /** Loads the list of applications again, after one joined or left. */
    reloadFleet: () => void;
};

export const NavigationContext = createContext<Navigation | null>(null);

export function useNavigation(): Navigation {
    const navigation = useContext(NavigationContext);
    if (!navigation) throw new Error('useNavigation outside a server');

    return navigation;
}
