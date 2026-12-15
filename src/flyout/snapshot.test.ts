import { describe, expect, it } from 'vitest';

import { parseSnapshot } from './snapshot.ts';

/** The JSON `snapshot.rs` sends, as its serialization test pins it. */
const SENT = {
    status: 'broadcasting',
    paused: false,
    restored: false,
    problem: null,
    track: {
        title: 'Midnight City',
        artist: 'M83',
        player: 'Spotify',
        playing: true,
    },
    bio: '🎧 M83 — Midnight City',
    emojiStatus: {
        customEmojiId: '5368324170671202286',
        nextPickAt: 1700000900,
    },
    players: [
        { name: 'Spotify', state: 'playing' },
        { name: 'vlc', state: 'idle' },
    ],
    needsSetup: false,
};

describe('parseSnapshot', () => {
    it('reads what the engine sends', () => {
        expect(parseSnapshot(SENT)).toEqual(SENT);
    });

    it('reads a snapshot in error', () => {
        const error = {
            ...SENT,
            status: 'error',
            problem: 'tokenRejected',
            bio: null,
            emojiStatus: null,
        };
        expect(parseSnapshot(error)).toEqual(error);
    });

    it('reads an emoji status that stays for the session', () => {
        const staying = {
            ...SENT,
            emojiStatus: { customEmojiId: '1', nextPickAt: null },
        };
        expect(parseSnapshot(staying)).toEqual(staying);
    });

    it('reads a snapshot with nothing playing', () => {
        const idle = {
            status: 'idle',
            paused: false,
            restored: true,
            problem: null,
            track: null,
            bio: null,
            emojiStatus: null,
            players: [],
            needsSetup: true,
        };
        expect(parseSnapshot(idle)).toEqual(idle);
    });

    it.each([
        ['a non-object', 'broadcasting'],
        ['null', null],
        ['an unknown status', { ...SENT, status: 'live' }],
        ['needsSetup missing', { ...SENT, needsSetup: undefined }],
        [
            'a track missing its player',
            { ...SENT, track: { title: 'A', artist: 'B', playing: true } },
        ],
        [
            'a track without playing',
            { ...SENT, track: { title: 'A', artist: 'B', player: 'C' } },
        ],
        ['a numeric bio', { ...SENT, bio: 22 }],
        ['emoji status missing', { ...SENT, emojiStatus: undefined }],
        [
            'an emoji status without its next pick',
            { ...SENT, emojiStatus: { customEmojiId: '1' } },
        ],
        [
            'an emoji status with a numeric id',
            { ...SENT, emojiStatus: { customEmojiId: 1, nextPickAt: 2 } },
        ],
        ['paused missing', { ...SENT, paused: undefined }],
        ['restored as a string', { ...SENT, restored: 'yes' }],
        ['an unknown problem', { ...SENT, status: 'error', problem: 'down' }],
        ['problem missing', { ...SENT, problem: undefined }],
        ['players missing', { ...SENT, players: undefined }],
        [
            'a player in an unknown state',
            { ...SENT, players: [{ name: 'A', state: 'stopped' }] },
        ],
        ['a player without a name', { ...SENT, players: [{ state: 'idle' }] }],
    ])('refuses %s', (_, value) => {
        expect(parseSnapshot(value)).toBeInstanceOf(Error);
    });
});
