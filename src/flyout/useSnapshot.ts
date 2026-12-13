import { invoke } from '@tauri-apps/api/core';

import { useLiveValue } from '@/lib/useLiveValue.ts';

import { parseSnapshot, type Snapshot } from './snapshot.ts';

/** The event `src-tauri/src/flyout.rs` sends each new snapshot as. */
const SNAPSHOT_EVENT = 'snapshot';

const fetchSnapshot = () => invoke('get_snapshot');

/** The engine's snapshot, kept current; `undefined` until the first arrives. */
export function useSnapshot(): Snapshot | undefined {
    return useLiveValue(SNAPSHOT_EVENT, fetchSnapshot, parseSnapshot);
}
