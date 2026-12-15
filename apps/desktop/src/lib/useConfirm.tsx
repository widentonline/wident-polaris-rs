import { type ReactNode, useState } from 'react';

import { ConfirmDialog } from '../components/ui';

/** What a confirmation asks: the question, what happens, and the button that does it. */
export interface Question {
    title: string;
    body?: ReactNode;
    confirm: string;
    tone?: 'primary' | 'danger';
}

/**
 * A dialog that asks before an action that cannot be undone. The window's own confirm dialog
 * does not show in every webview, so the page draws its own: render `dialog` once, and call `ask`
 * with the question and the action to run on yes.
 */
export function useConfirm(): { dialog: ReactNode; ask: (question: Question, action: () => void) => void } {
    const [pending, setPending] = useState<{ question: Question; action: () => void }>();

    const dialog = pending && (
        <ConfirmDialog
            {...pending.question}
            onCancel={() => setPending(undefined)}
            onConfirm={() => {
                setPending(undefined);
                pending.action();
            }}
        />
    );

    return { dialog, ask: (question, action) => setPending({ question, action }) };
}
