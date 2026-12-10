import { useEffect, useState } from 'react';

/**
 * A second click within a few seconds confirms: the first only arms the button. The window's
 * own confirm dialog does not show in every webview.
 */
export function useConfirm(): [armed: string | null, ask: (key: string, action: () => void) => void] {
    const [armed, setArmed] = useState<string | null>(null);

    useEffect(() => {
        if (armed === null) return;
        const timer = window.setTimeout(() => setArmed(null), 3000);

        return () => window.clearTimeout(timer);
    }, [armed]);

    const ask = (key: string, action: () => void) => {
        if (armed === key) {
            setArmed(null);
            action();
        } else {
            setArmed(key);
        }
    };

    return [armed, ask];
}
