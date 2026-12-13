import { isRecord } from '@/lib/parse.ts';

/** The app's color scheme: `Theme` in `src-tauri/src/settings.rs`. */
export type Theme = 'system' | 'light' | 'dark';

/** The user's settings: `Settings` in `src-tauri/src/settings.rs`. */
export interface Settings {
    readonly theme: Theme;
    /** Shown before `Artist — Title` in the bio; empty for none. */
    readonly bioPrefix: string;
    readonly restoreOnQuitOrSleep: boolean;
}

/** The longest bio prefix, in UTF-16 code units: `BIO_PREFIX_LIMIT` in `settings.rs`. */
export const BIO_PREFIX_LIMIT = 16;

const THEMES: readonly Theme[] = ['system', 'light', 'dark'];

/** The settings in `value`, or an Error naming the part of it that is not one. */
export function parseSettings(value: unknown): Settings | Error {
    if (!isRecord(value)) {
        return new Error('the settings are not an object');
    }
    const theme = THEMES.find((known) => known === value['theme']);
    if (theme === undefined) {
        return new Error('theme is not a known theme');
    }
    const { bioPrefix, restoreOnQuitOrSleep } = value;
    if (typeof bioPrefix !== 'string') {
        return new Error('bioPrefix is not a string');
    }
    if (typeof restoreOnQuitOrSleep !== 'boolean') {
        return new Error('restoreOnQuitOrSleep is not a boolean');
    }
    return { theme, bioPrefix, restoreOnQuitOrSleep };
}
