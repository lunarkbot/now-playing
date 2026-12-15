import { describe, expect, it } from 'vitest';

import { parseAutostart } from './autostart.ts';

describe('parseAutostart', () => {
    it('reads every state Rust sends', () => {
        for (const state of [
            'unavailable',
            'off',
            'on',
            'offByUser',
            'offByPolicy',
            'onByPolicy',
        ]) {
            expect(parseAutostart(state)).toBe(state);
        }
    });

    it('refuses anything else', () => {
        for (const value of ['enabled', 'OffByUser', true, null, undefined]) {
            expect(parseAutostart(value)).toBeInstanceOf(Error);
        }
    });
});
