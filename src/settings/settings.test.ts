import { describe, expect, it } from 'vitest';

import { isChosen, parseSettings, type Settings } from './settings.ts';

/** The JSON `settings.rs` sends, as its serialization test pins it. */
const SENT = {
    theme: 'system',
    bioPrefix: '🎧',
    restoreOnQuitOrSleep: true,
    leaveManualEdits: true,
    editCheck: 'every30s',
    players: [
        { appId: 'Spotify.exe', name: 'Spotify', allowed: true },
        { appId: 'vlc.exe', name: 'vlc', allowed: false },
    ],
    musicOnly: false,
    emojiMode: 'everyN',
    emojiInterval: 10,
    emojiSet: [
        { id: '5368324170671202286', picked: true },
        { id: '111', picked: false },
    ],
    fixedEmoji: '111',
};

describe('parseSettings', () => {
    it('reads what Rust sends', () => {
        expect(parseSettings(SENT)).toEqual(SENT);
    });

    it('reads no fixed emoji', () => {
        const none = { ...SENT, fixedEmoji: null };
        expect(parseSettings(none)).toEqual(none);
    });

    it.each([
        ['a non-object', 'system'],
        ['an unknown theme', { ...SENT, theme: 'sepia' }],
        ['a numeric prefix', { ...SENT, bioPrefix: 1 }],
        ['restore missing', { ...SENT, restoreOnQuitOrSleep: undefined }],
        ['manual edits as a string', { ...SENT, leaveManualEdits: 'on' }],
        ['an unknown edit check', { ...SENT, editCheck: 'every5s' }],
        ['music only missing', { ...SENT, musicOnly: undefined }],
        ['players not a list', { ...SENT, players: {} }],
        [
            'a player without its allow flag',
            { ...SENT, players: [{ appId: 'a', name: 'a' }] },
        ],
        ['an unknown emoji mode', { ...SENT, emojiMode: 'always' }],
        ['an interval not offered', { ...SENT, emojiInterval: 7 }],
        ['an interval as a string', { ...SENT, emojiInterval: '10' }],
        ['an emoji set not a list', { ...SENT, emojiSet: null }],
        [
            'an emoji with a numeric id',
            { ...SENT, emojiSet: [{ id: 111, picked: true }] },
        ],
        ['a numeric fixed emoji', { ...SENT, fixedEmoji: 111 }],
        ['fixed emoji missing', { ...SENT, fixedEmoji: undefined }],
    ])('refuses %s', (_, value) => {
        expect(parseSettings(value)).toBeInstanceOf(Error);
    });
});

describe('isChosen', () => {
    const settings = parseSettings(SENT);
    if (settings instanceof Error) {
        throw settings;
    }

    it('follows the picks in the random modes', () => {
        expect(isChosen(settings, '5368324170671202286', true)).toBe(true);
        expect(isChosen(settings, '111', false)).toBe(false);
    });

    it('follows only the fixed emoji in the fixed mode', () => {
        const fixed: Settings = { ...settings, emojiMode: 'fixed' };
        expect(isChosen(fixed, '5368324170671202286', true)).toBe(false);
        expect(isChosen(fixed, '111', false)).toBe(true);
    });
});
