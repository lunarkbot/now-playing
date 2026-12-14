import { describe, expect, it } from 'vitest';

import { parseBusinessCheck } from './business.ts';

/** The JSON `setup.rs` sends, as its serialization test pins it. */
const SENT = {
    active: true,
    canEditBio: true,
    reachesChats: false,
    movesStarsOrGifts: false,
    ready: true,
};

describe('parseBusinessCheck', () => {
    it('reads what setup.rs sends', () => {
        expect(parseBusinessCheck(SENT)).toEqual(SENT);
    });

    it.each([
        ['null', null],
        ['ready missing', { ...SENT, ready: undefined }],
        [
            'movesStarsOrGifts missing',
            { ...SENT, movesStarsOrGifts: undefined },
        ],
        ['active as a string', { ...SENT, active: 'yes' }],
    ])('refuses %s', (_, value) => {
        expect(parseBusinessCheck(value)).toBeInstanceOf(Error);
    });
});
