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
 * Asks Rust to keep `settings`; resolves to whether it did. Every window, this one too,
 * hears the settings kept as the settings event. A refusal is logged and changes nothing.
 */
export function saveSettings(settings: Settings): Promise<boolean> {
    return invoke('set_settings', { settings }).then(
        () => true,
        (error: unknown) => {
            console.error('Could not save the settings:', error);
            return false;
        },
    );
}
