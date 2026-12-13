import { listen } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';

/**
 * A value Rust keeps and resends as `event` when it changes: asked once through `fetch`, then
 * followed. Both pass through `parse`; `undefined` until the first arrives.
 */
export function useLiveValue<T>(
    event: string,
    fetch: () => Promise<unknown>,
    parse: (value: unknown) => T | Error,
): T | undefined {
    const [value, setValue] = useState<T>();

    useEffect(() => {
        let live = true;
        // An answer to the first request may come after a newer event: the event wins.
        let heard = false;
        const accept = (raw: unknown) => {
            const parsed = parse(raw);
            if (parsed instanceof Error) {
                console.error(`Ignored "${event}": ${parsed.message}`);
            } else if (live) {
                setValue(parsed);
            }
        };
        const unlisten = listen<unknown>(event, (message) => {
            heard = true;
            accept(message.payload);
        });
        // Asked once listening: a value sent in between would otherwise be missed.
        unlisten
            .then(() => (live ? fetch() : undefined))
            .then((raw) => {
                if (!heard && raw !== undefined) {
                    accept(raw);
                }
            })
            .catch((error: unknown) => {
                console.error(`Could not read "${event}":`, error);
            });
        return () => {
            live = false;
            unlisten
                .then((stop) => {
                    stop();
                })
                .catch((error: unknown) => {
                    console.error(
                        `Could not stop listening for "${event}":`,
                        error,
                    );
                });
        };
    }, [event, fetch, parse]);

    return value;
}
