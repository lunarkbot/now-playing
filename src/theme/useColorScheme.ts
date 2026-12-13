import { useEffect, useLayoutEffect, useState } from 'react';

const DARK_QUERY = '(prefers-color-scheme: dark)';

/** A color scheme the tokens in `index.css` are drawn for. */
export type ColorScheme = 'light' | 'dark';

/** The system's color scheme, kept on `<html>` as the `.dark` class the tokens read. */
export function useColorScheme(): ColorScheme {
    const [dark, setDark] = useState(
        () => window.matchMedia(DARK_QUERY).matches,
    );

    useEffect(() => {
        const query = window.matchMedia(DARK_QUERY);
        const onChange = (event: MediaQueryListEvent) => {
            setDark(event.matches);
        };
        query.addEventListener('change', onChange);
        return () => {
            query.removeEventListener('change', onChange);
        };
    }, []);

    // Before the first paint: a dark system would otherwise get one frame of light tokens.
    useLayoutEffect(() => {
        document.documentElement.classList.toggle('dark', dark);
    }, [dark]);

    return dark ? 'dark' : 'light';
}
