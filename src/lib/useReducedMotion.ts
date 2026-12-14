import { useEffect, useState } from 'react';

/** On when Windows' "Animation effects" are off. */
const REDUCED_QUERY = '(prefers-reduced-motion: reduce)';

/** Whether the user asked the system for less motion, followed as they change it. */
export function useReducedMotion(): boolean {
    const [reduced, setReduced] = useState(
        () => window.matchMedia(REDUCED_QUERY).matches,
    );

    useEffect(() => {
        const query = window.matchMedia(REDUCED_QUERY);
        const onChange = (event: MediaQueryListEvent) => {
            setReduced(event.matches);
        };
        query.addEventListener('change', onChange);
        return () => {
            query.removeEventListener('change', onChange);
        };
    }, []);

    return reduced;
}
