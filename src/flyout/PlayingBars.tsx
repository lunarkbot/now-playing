import { useEffect, useLayoutEffect, useRef } from 'react';

import { useReducedMotion } from '@/lib/useReducedMotion.ts';
import { cn } from '@/lib/utils.ts';
import { useWindowFocused } from '@/lib/useWindowFocused.ts';

/** The height every bar rests at, as in the tray's idle icon; in sixteenths of the size. */
const REST = 4;

/** How long the bars take to come to rest, or to leave it for a moving one. */
const SETTLE_MS = 320;

/** A bar of the app's mark, in sixteenths of the size. */
interface Bar {
    /** Its height in the mark. */
    readonly height: number;
    /** The heights it moves through while the track plays, starting and ending at rest. */
    readonly moves: readonly number[];
    /** How long one pass takes; periods differ so the bars never line up. */
    readonly period: number;
}

const BARS: readonly Bar[] = [
    { height: 6, moves: [REST, 10, 6, 13, 5, 9, REST], period: 1200 },
    { height: 12, moves: [REST, 14, 8, 12, 5, 14, REST], period: 1000 },
    { height: 8, moves: [REST, 8, 13, 6, 11, 7, REST], period: 1400 },
    { height: 14, moves: [REST, 12, 7, 14, 9, 6, REST], period: 1100 },
];

/**
 * The app's four bars, moving like an equalizer while `live` and on screen, else low and grey
 * as the tray's idle icon. Still, in the mark's own shape, when Windows asks for less motion.
 */
export function PlayingBars({ live, size }: { live: boolean; size: number }) {
    const bars = useRef<(HTMLSpanElement | null)[]>([]);
    const placed = useRef(false);
    const reduced = useReducedMotion();
    // The flyout keeps its page while hidden, and hides once it loses the focus.
    const shown = useWindowFocused();
    const moving = live && shown;
    const unit = size / 16;

    // Before paint, so a bar is never drawn without its height.
    useLayoutEffect(() => {
        const first = !placed.current;
        placed.current = true;
        const px = (height: number) => `${String(height * unit)}px`;
        BARS.forEach((shape, index) => {
            const bar = bars.current[index];
            if (bar === undefined || bar === null) {
                return;
            }
            // Read before cancelling: a bar stopped mid-move comes to rest from where it is.
            const from = getComputedStyle(bar).height;
            for (const running of bar.getAnimations()) {
                running.cancel();
            }
            if (reduced) {
                bar.style.height = px(live ? shape.height : REST);
                return;
            }
            bar.style.height = px(REST);
            const settle =
                !first && Math.abs(parseFloat(from) - REST * unit) > 0.5;
            if (settle) {
                bar.animate([{ height: from }, { height: px(REST) }], {
                    duration: SETTLE_MS,
                    easing: 'ease-out',
                });
            }
            if (moving) {
                bar.animate(
                    shape.moves.map((height) => ({ height: px(height) })),
                    {
                        duration: shape.period,
                        delay: settle ? SETTLE_MS : 0,
                        iterations: Infinity,
                        easing: 'ease-in-out',
                    },
                );
            }
        });
    }, [live, moving, reduced, unit]);

    // An endless animation would outlive its bar.
    useEffect(() => {
        const mounted = [...bars.current];
        return () => {
            for (const bar of mounted) {
                for (const running of bar?.getAnimations() ?? []) {
                    running.cancel();
                }
            }
        };
    }, []);

    return (
        <div
            aria-hidden="true"
            className={cn(
                'flex shrink-0 items-center justify-center transition-colors duration-300',
                live
                    ? 'text-primary-subtle-foreground'
                    : 'text-muted-foreground',
            )}
            style={{ width: size, height: size, gap: 2 * unit }}
        >
            {BARS.map((shape, index) => (
                <span
                    key={shape.period}
                    ref={(bar) => {
                        bars.current[index] = bar;
                    }}
                    className="rounded-full bg-current"
                    style={{ width: 2 * unit }}
                />
            ))}
        </div>
    );
}
