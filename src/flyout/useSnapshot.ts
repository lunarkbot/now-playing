import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';

import { parseSnapshot, type Snapshot } from './snapshot.ts';

/** The event `src-tauri/src/flyout.rs` sends each new snapshot as. */
const SNAPSHOT_EVENT = 'snapshot';

/** The engine's snapshot, kept current; `undefined` until the first arrives. */
export function useSnapshot(): Snapshot | undefined {
    const [snapshot, setSnapshot] = useState<Snapshot>();

    useEffect(() => {
        let live = true;
        // An answer to the first request may come after a newer event: the event wins.
        let heard = false;
        const accept = (value: unknown) => {
            const parsed = parseSnapshot(value);
            if (parsed instanceof Error) {
                console.error(`Ignored a snapshot: ${parsed.message}`);
            } else if (live) {
                setSnapshot(parsed);
            }
        };
        const unlisten = listen<unknown>(SNAPSHOT_EVENT, (event) => {
            heard = true;
            accept(event.payload);
        });
        // Asked once listening: a snapshot sent in between would otherwise be missed.
        unlisten
            .then(() => (live ? invoke('get_snapshot') : undefined))
            .then((value) => {
                if (!heard && value !== undefined) {
                    accept(value);
                }
            })
            .catch((error: unknown) => {
                console.error('Could not read the snapshot:', error);
            });
        return () => {
            live = false;
            unlisten
                .then((stop) => {
                    stop();
                })
                .catch((error: unknown) => {
                    console.error(
                        'Could not stop listening for snapshots:',
                        error,
                    );
                });
        };
    }, []);

    return snapshot;
}
