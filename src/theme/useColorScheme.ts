import { useEffect, useLayoutEffect, useState } from 'react';

import type { Theme } from '@/settings/settings.ts';

const DARK_QUERY = '(prefers-color-scheme: dark)';

/** A color scheme the tokens in `index.css` are drawn for. */
export type ColorScheme = 'light' | 'dark';

/** The scheme for `theme`: the system's while it follows Windows. */
export function resolveScheme(theme: Theme, systemDark: boolean): ColorScheme {
    if (theme === 'system') {
        return systemDark ? 'dark' : 'light';
    }
    return theme;
}

/** The scheme for `theme`, kept on `<html>` as the `.dark` class the tokens read. */
export function useColorScheme(theme: Theme): ColorScheme {
    const [systemDark, setSystemDark] = useState(
        () => window.matchMedia(DARK_QUERY).matches,
    );

    useEffect(() => {
        const query = window.matchMedia(DARK_QUERY);
        const onChange = (event: MediaQueryListEvent) => {
            setSystemDark(event.matches);
        };
        query.addEventListener('change', onChange);
        return () => {
            query.removeEventListener('change', onChange);
        };
    }, []);

    const scheme = resolveScheme(theme, systemDark);

    // Before the first paint: a dark scheme would otherwise get one frame of light tokens.
    useLayoutEffect(() => {
        document.documentElement.classList.toggle('dark', scheme === 'dark');
    }, [scheme]);

    return scheme;
}
