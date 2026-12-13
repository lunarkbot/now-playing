import { invoke } from '@tauri-apps/api/core';
import { type RefObject, useEffect } from 'react';

/** Keeps the flyout window as tall as the element in `ref`. */
export function useFitWindow(ref: RefObject<HTMLElement | null>): void {
    useEffect(() => {
        const element = ref.current;
        if (element === null) {
            return;
        }
        const observer = new ResizeObserver(() => {
            invoke('fit_flyout', {
                height: Math.ceil(element.getBoundingClientRect().height),
            }).catch((error: unknown) => {
                console.error('Could not size the flyout:', error);
            });
        });
        observer.observe(element);
        return () => {
            observer.disconnect();
        };
    }, [ref]);
}
