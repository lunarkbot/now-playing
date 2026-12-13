import { invoke } from '@tauri-apps/api/core';

import { useLiveValue } from '@/lib/useLiveValue.ts';

import { parseSettings, type Settings } from './settings.ts';

/** The event `src-tauri/src/commands/settings.rs` sends to every window on a change. */
const SETTINGS_EVENT = 'settings';

const fetchSettings = () => invoke('get_settings');

/** The settings in force, kept current; `undefined` until they arrive. */
export function useSettings(): Settings | undefined {
    return useLiveValue(SETTINGS_EVENT, fetchSettings, parseSettings);
}

/**
 * Asks Rust to apply `patch` to the settings in force; resolves to the settings kept, or
 * `null` if refused. Only the fields given change, so two quick saves cannot undo each other.
 * Every window, this one too, also hears the settings kept as the settings event.
 */
export function saveSettings(
    patch: Partial<Settings>,
): Promise<Settings | null> {
    return invoke('set_settings', { patch }).then(
        (kept) => {
            const parsed = parseSettings(kept);
            if (parsed instanceof Error) {
                console.error(`Ignored the saved settings: ${parsed.message}`);
                return null;
            }
            return parsed;
        },
        (error: unknown) => {
            console.error('Could not save the settings:', error);
            return null;
        },
    );
}
