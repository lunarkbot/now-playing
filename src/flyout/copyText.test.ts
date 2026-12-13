import { describe, expect, it } from 'vitest';

import { copyText } from './copyText.ts';

describe('copyText', () => {
    it('names the artist and the title', () => {
        expect(
            copyText({
                title: 'Midnight City',
                artist: 'M83',
                player: 'Spotify',
            }),
        ).toBe('M83 — Midnight City');
    });

    it('is the title alone without an artist', () => {
        expect(
            copyText({
                title: 'Midnight City',
                artist: '  ',
                player: 'Spotify',
            }),
        ).toBe('Midnight City');
    });

    it('trims the parts as the bio does', () => {
        expect(
            copyText({
                title: ' Midnight City ',
                artist: ' M83 ',
                player: 'Spotify',
            }),
        ).toBe('M83 — Midnight City');
    });
});
