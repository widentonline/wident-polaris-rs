import { useCallback, useEffect, useRef, useState } from 'react';

import { message } from '../api/client';

export type Loaded<T> = {
    data: T | undefined;
    error: string | undefined;
    loading: boolean;
    reload: () => void;
};

/**
 * Loads with `load` now, again whenever `deps` change, and every `every` milliseconds while the
 * window is visible. A slow answer never overwrites a newer one.
 */
export function usePoll<T>(load: () => Promise<T>, deps: unknown[], every: number | null = 5000): Loaded<T> {
    const [data, setData] = useState<T>();
    const [error, setError] = useState<string>();
    const [loading, setLoading] = useState(true);
    const generation = useRef(0);

    // eslint-disable-next-line react-hooks/exhaustive-deps
    const run = useCallback(load, deps);

    const reload = useCallback(() => {
        const mine = ++generation.current;
        setLoading(true);
        run()
            .then((value) => {
                if (mine !== generation.current) return;
                setData(value);
                setError(undefined);
            })
            .catch((failure) => {
                if (mine === generation.current) setError(message(failure));
            })
            .finally(() => {
                if (mine === generation.current) setLoading(false);
            });
    }, [run]);

    useEffect(() => {
        setData(undefined);
        reload();
    }, [reload]);

    useEffect(() => {
        if (every === null) return;
        const timer = window.setInterval(() => {
            if (document.visibilityState === 'visible') reload();
        }, every);
        // A window that was covered or minimised skipped its refreshes: catch up the moment it
        // shows again, not at the next tick.
        const shown = () => {
            if (document.visibilityState === 'visible') reload();
        };
        document.addEventListener('visibilitychange', shown);
        window.addEventListener('focus', shown);

        return () => {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', shown);
            window.removeEventListener('focus', shown);
        };
    }, [reload, every]);

    return { data, error, loading, reload };
}

/** The value, once it has stopped changing for `ms` milliseconds: for search boxes. */
export function useDebounced<T>(value: T, ms = 250): T {
    const [settled, setSettled] = useState(value);

    useEffect(() => {
        const timer = window.setTimeout(() => setSettled(value), ms);

        return () => window.clearTimeout(timer);
    }, [value, ms]);

    return settled;
}
