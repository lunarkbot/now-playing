import { invoke } from '@tauri-apps/api/core';
import { useEffect } from 'react';

import type { ColorScheme } from './useColorScheme.ts';

/**
 * Puts Mica behind the window, tinted for `scheme`. Where Mica is unavailable, marks
 * `<html>` with `no-native-backdrop` and `index.css` paints a solid background.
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
            });
        return () => {
            stale = true;
        };
    }, [scheme]);
}
