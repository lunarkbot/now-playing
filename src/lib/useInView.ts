import { type RefObject, useEffect, useState } from 'react';

/**
 * Whether the element in `ref` is on screen now, and whether it ever was. Inside a scrolled
 * box, only the part the box shows counts.
 */
export function useInView(ref: RefObject<Element | null>): {
    now: boolean;
    ever: boolean;
} {
    const [now, setNow] = useState(false);
    const [ever, setEver] = useState(false);
    useEffect(() => {
        const element = ref.current;
        if (element === null) {
            return;
        }
        const observer = new IntersectionObserver((entries) => {
            const seen = entries.at(-1)?.isIntersecting ?? false;
            setNow(seen);
            if (seen) {
                setEver(true);
            }
        });
        observer.observe(element);
        return () => {
            observer.disconnect();
        };
    }, [ref]);
    return { now, ever };
}
