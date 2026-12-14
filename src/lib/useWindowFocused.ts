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
        const unlisten = getCurrentWindow().onFocusChanged(({ payload }) => {
            if (live) {
                setFocused(payload);
            }
        });
        unlisten.catch((error: unknown) => {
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
