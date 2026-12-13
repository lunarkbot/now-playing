import { invoke } from '@tauri-apps/api/core';
import { useEffect } from 'react';

import type { ColorScheme } from './useColorScheme.ts';

/**
 * Puts the window's backdrop behind it, tinted for `scheme`, then shows the window if Rust
 * kept it hidden for this. Where the backdrop is unavailable, marks `<html>` with
 * `no-native-backdrop` and `index.css` paints a solid background.
 */
export function useWindowBackdrop(scheme: ColorScheme): void {
    useEffect(() => {
        // A later scheme's answer, or none after unmounting, must not be overwritten by this one.
        let stale = false;
        const markFallback = (on: boolean) => {
            if (!stale) {
                document.documentElement.classList.toggle(
                    'no-native-backdrop',
                    on,
                );
            }
        };
        invoke('apply_window_backdrop', { dark: scheme === 'dark' })
            .then((applied) => {
                markFallback(applied !== true);
            })
            .catch(() => {
                markFallback(true);
            })
            .then(() => (stale ? undefined : invoke('reveal_window')))
            .catch((error: unknown) => {
                console.error('Could not show the window:', error);
            });
        return () => {
            stale = true;
        };
    }, [scheme]);
}
