import { invoke } from '@tauri-apps/api/core';

import { useLiveValue } from '@/lib/useLiveValue.ts';

import {
    parseSettings,
    type Settings,
    type SettingsPatch,
} from './settings.ts';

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
export function saveSettings(patch: SettingsPatch): Promise<Settings | null> {
    return keep(invoke('set_settings', { patch }));
}

/** Lets the player `appId` be shown, or not. */
export function setPlayerAllowed(appId: string, allowed: boolean): void {
    void keep(invoke('set_player_allowed', { appId, allowed }));
}

/** Forgets the player `appId` until it is seen again. */
export function removePlayer(appId: string): void {
    void keep(invoke('remove_player', { appId }));
}

/**
 * Adds the custom emoji `id` to the set; resolves to `null`, or to why it was refused, such
 * as an id that is not one.
 */
export function addEmoji(id: string): Promise<string | null> {
    return invoke('add_emoji', { id }).then(
        () => null,
        (error: unknown) => {
            console.error('Could not add the emoji:', error);
            // A refused command's error is the message `SettingsError` serializes to.
            return typeof error === 'string' ? error : 'it could not be added';
        },
    );
}

/** Adds the custom emoji of `ids` the set lacks. */
export function addEmojiList(ids: readonly string[]): void {
    void keep(invoke('add_emoji_list', { ids }));
}

/** Lets the random modes pick the emoji `id`, or not. */
export function setEmojiPicked(id: string, picked: boolean): void {
    void keep(invoke('set_emoji_picked', { id, picked }));
}

/** Lets the random modes pick every emoji of the set, or none. */
export function setAllEmojiPicked(picked: boolean): void {
    void keep(invoke('set_all_emoji_picked', { picked }));
}

/** Makes the emoji `id` the fixed one, or, with `chosen` false, none. */
export function setFixedEmoji(id: string, chosen: boolean): void {
    void keep(invoke('set_fixed_emoji', { id, chosen }));
}

/** Takes the emoji `id` out of the set. */
export function removeEmoji(id: string): void {
    void keep(invoke('remove_emoji', { id }));
}

/** The settings a command kept, or `null` if it was refused, which is logged. */
function keep(answer: Promise<unknown>): Promise<Settings | null> {
    return answer.then(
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
