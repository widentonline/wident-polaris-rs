import { createContext, useContext } from 'react';

import type { Api } from '../api/client';

export type Screen = 'dashboard' | 'queues' | 'jobs' | 'failed' | 'metrics' | 'batches' | 'servers';

/** Where a screen opens, when another screen sends the user there. */
export type Focus = {
    connection?: string;
    queue?: string;
    search?: string;
    outcome?: string;
};

export type Navigation = {
    api: Api;
    go: (screen: Screen, focus?: Focus) => void;
    focus: Focus;
};

export const NavigationContext = createContext<Navigation | null>(null);

export function useNavigation(): Navigation {
    const navigation = useContext(NavigationContext);
    if (!navigation) throw new Error('useNavigation outside a server');

    return navigation;
}
