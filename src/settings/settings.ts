import { isRecord } from '@/lib/parse.ts';

/** The app's color scheme: `Theme` in `src-tauri/src/settings.rs`. */
export type Theme = 'system' | 'light' | 'dark';

/** How often the bio is read for a hand edit: `EditCheck` in `src-tauri/src/settings.rs`. */
export type EditCheck = 'trackChange' | 'every30s' | 'every60s';

/** How the emoji status is chosen: `EmojiMode` in `src-tauri/src/settings.rs`. */
export type EmojiMode = 'eachSession' | 'everyN' | 'fixed';

/** A custom emoji in the user's set: `SetEmoji` in `src-tauri/src/settings.rs`. */
export interface SetEmoji {
    readonly id: string;
    /** The random modes may pick it. */
    readonly picked: boolean;
}

/** A player the app has seen: `KnownPlayer` in `src-tauri/src/settings.rs`. */
export interface KnownPlayer {
    readonly appId: string;
    readonly name: string;
    readonly allowed: boolean;
}

/** The user's settings: `Settings` in `src-tauri/src/settings.rs`. */
export interface Settings {
    readonly theme: Theme;
    /** Shown before `Artist — Title` in the bio; empty for none. */
    readonly bioPrefix: string;
    readonly restoreOnQuitOrSleep: boolean;
    /** When the user changes the bio by hand, leave it to them and pause broadcasting. */
    readonly leaveManualEdits: boolean;
    readonly editCheck: EditCheck;
    /** Every player the app has seen, browsers left out, in the order first seen. */
    readonly players: readonly KnownPlayer[];
    /** Show only what a player marks as music. */
    readonly musicOnly: boolean;
    readonly emojiMode: EmojiMode;
    /** The minutes between two emoji in the `everyN` mode, one of `EMOJI_INTERVALS`. */
    readonly emojiInterval: number;
    /** The custom emoji the user added, in the order added. */
    readonly emojiSet: readonly SetEmoji[];
    /** The emoji of the `fixed` mode, one of the set; `null` for none. */
    readonly fixedEmoji: string | null;
}

/** The settings a save may change; players and emoji change through their own commands. */
export type SettingsPatch = Partial<
    Omit<Settings, 'players' | 'emojiSet' | 'fixedEmoji'>
>;

/** The minutes the user may pick between two emoji: `EMOJI_INTERVALS` in `settings.rs`. */
export const EMOJI_INTERVALS: readonly number[] = [5, 10, 15, 30, 60];

/** The longest bio prefix, in UTF-16 code units: `BIO_PREFIX_LIMIT` in `settings.rs`. */
export const BIO_PREFIX_LIMIT = 16;

const THEMES: readonly Theme[] = ['system', 'light', 'dark'];
const EDIT_CHECKS: readonly EditCheck[] = [
    'trackChange',
    'every30s',
    'every60s',
];
const EMOJI_MODES: readonly EmojiMode[] = ['eachSession', 'everyN', 'fixed'];

/** The settings in `value`, or an Error naming the part of it that is not one. */
export function parseSettings(value: unknown): Settings | Error {
    if (!isRecord(value)) {
        return new Error('the settings are not an object');
    }
    const theme = THEMES.find((known) => known === value['theme']);
    if (theme === undefined) {
        return new Error('theme is not a known theme');
    }
    const { bioPrefix, restoreOnQuitOrSleep, leaveManualEdits } = value;
    if (typeof bioPrefix !== 'string') {
        return new Error('bioPrefix is not a string');
    }
    if (
        typeof restoreOnQuitOrSleep !== 'boolean' ||
        typeof leaveManualEdits !== 'boolean'
    ) {
        return new Error(
            'restoreOnQuitOrSleep and leaveManualEdits need to be booleans',
        );
    }
    const editCheck = EDIT_CHECKS.find((known) => known === value['editCheck']);
    if (editCheck === undefined) {
        return new Error('editCheck is not a known edit check');
    }
    const { musicOnly } = value;
    if (typeof musicOnly !== 'boolean') {
        return new Error('musicOnly is not a boolean');
    }
    const players = parsePlayers(value['players']);
    if (players instanceof Error) {
        return players;
    }
    const emojiMode = EMOJI_MODES.find((known) => known === value['emojiMode']);
    if (emojiMode === undefined) {
        return new Error('emojiMode is not a known emoji mode');
    }
    const emojiInterval = EMOJI_INTERVALS.find(
        (known) => known === value['emojiInterval'],
    );
    if (emojiInterval === undefined) {
        return new Error('emojiInterval is not one of the intervals offered');
    }
    const emojiSet = parseEmojiSet(value['emojiSet']);
    if (emojiSet instanceof Error) {
        return emojiSet;
    }
    const { fixedEmoji } = value;
    if (fixedEmoji !== null && typeof fixedEmoji !== 'string') {
        return new Error('fixedEmoji is neither a string nor null');
    }
    return {
        theme,
        bioPrefix,
        restoreOnQuitOrSleep,
        leaveManualEdits,
        editCheck,
        players,
        musicOnly,
        emojiMode,
        emojiInterval,
        emojiSet,
        fixedEmoji,
    };
}

function parseEmojiSet(value: unknown): SetEmoji[] | Error {
    if (!Array.isArray(value)) {
        return new Error('emojiSet is not an array');
    }
    const set: SetEmoji[] = [];
    for (const [index, raw] of value.entries()) {
        if (!isRecord(raw)) {
            return new Error(`emojiSet[${String(index)}] is not an object`);
        }
        const { id, picked } = raw;
        if (typeof id !== 'string' || typeof picked !== 'boolean') {
            return new Error(
                `emojiSet[${String(index)}] needs a string id and a boolean picked`,
            );
        }
        set.push({ id, picked });
    }
    return set;
}

function parsePlayers(value: unknown): KnownPlayer[] | Error {
    if (!Array.isArray(value)) {
        return new Error('players is not an array');
    }
    const players: KnownPlayer[] = [];
    for (const [index, raw] of value.entries()) {
        if (!isRecord(raw)) {
            return new Error(`players[${String(index)}] is not an object`);
        }
        const { appId, name, allowed } = raw;
        if (
            typeof appId !== 'string' ||
            typeof name !== 'string' ||
            typeof allowed !== 'boolean'
        ) {
            return new Error(
                `players[${String(index)}] needs a string appId and name and a boolean allowed`,
            );
        }
        players.push({ appId, name, allowed });
    }
    return players;
}

/** Whether the emoji `id` is in use: the fixed one in the fixed mode, else a picked one. */
export function isChosen(
    settings: Settings,
    id: string,
    picked: boolean,
): boolean {
    return settings.emojiMode === 'fixed' ? settings.fixedEmoji === id : picked;
}
