import { describe, expect, it } from 'vitest';

import { botHandle, parseBotProfile, parseTokenCheckError } from './bot.ts';

describe('parseBotProfile', () => {
    it('reads what setup.rs sends', () => {
        const sent = { name: 'Friend', username: 'friend_np_bot' };
        expect(parseBotProfile(sent)).toEqual(sent);
        const unnamed = { name: 'Friend', username: null };
        expect(parseBotProfile(unnamed)).toEqual(unnamed);
    });

    it.each([
        ['null', null],
        ['a missing name', { username: 'a' }],
        ['a numeric username', { name: 'A', username: 1 }],
        ['a missing username', { name: 'A' }],
    ])('refuses %s', (_, value) => {
        expect(parseBotProfile(value)).toBeInstanceOf(Error);
    });
});

describe('parseTokenCheckError', () => {
    it('reads the reasons setup.rs sends', () => {
        expect(parseTokenCheckError('rejected')).toBe('rejected');
        expect(parseTokenCheckError('notAToken')).toBe('notAToken');
    });

    it('takes anything else for an internal failure', () => {
        expect(parseTokenCheckError('window not found')).toBe('internal');
        expect(parseTokenCheckError(undefined)).toBe('internal');
    });
});

describe('botHandle', () => {
    it('prefers the username', () => {
        expect(botHandle({ name: 'Friend', username: 'friend_np_bot' })).toBe(
            '@friend_np_bot',
        );
        expect(botHandle({ name: 'Friend', username: null })).toBe('Friend');
    });
});
