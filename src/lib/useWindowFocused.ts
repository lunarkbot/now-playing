import { getCurrentWindow } from '@tauri-apps/api/window';
import { useEffect, useState } from 'react';

/**
 * Whether this window has the focus, followed as it changes. The flyout hides once it loses
 * the focus, so for it this is also whether it is on screen.
 */
export function useWindowFocused(): boolean {
    const [focused, setFocused] = useState(() => document.hasFocus());

    useEffect(() => {
        let live = true;
        // An answer to the read below may come after a newer event: the event wins.
        let heard = false;
        const current = getCurrentWindow();
        const unlisten = current.onFocusChanged(({ payload }) => {
            heard = true;
            if (live) {
                setFocused(payload);
            }
        });
        // Read once listening: a change between the first render and then would be missed.
        unlisten
            .then(() => (live ? current.isFocused() : undefined))
            .then((now) => {
                if (live && !heard && now !== undefined) {
                    setFocused(now);
                }
            })
            .catch((error: unknown) => {
                console.error('Could not follow the window focus:', error);
            });
        return () => {
            live = false;
            unlisten
                .then((stop) => {
                    stop();
                })
                .catch((error: unknown) => {
                    console.error(
                        'Could not stop following the window focus:',
                        error,
                    );
                });
        };
    }, []);

    return focused;
}
