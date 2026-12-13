import { describe, expect, it } from 'vitest';

import { parseSettings } from './settings.ts';

/** The JSON `settings.rs` sends, as its serialization test pins it. */
const SENT = {
    theme: 'system',
    bioPrefix: '🎧',
    restoreOnQuitOrSleep: true,
    leaveManualEdits: true,
    editCheck: 'every30s',
};

describe('parseSettings', () => {
    it('reads what Rust sends', () => {
        expect(parseSettings(SENT)).toEqual(SENT);
    });

    it.each([
        ['a non-object', 'system'],
        ['an unknown theme', { ...SENT, theme: 'sepia' }],
        ['a numeric prefix', { ...SENT, bioPrefix: 1 }],
        ['restore missing', { ...SENT, restoreOnQuitOrSleep: undefined }],
        ['manual edits as a string', { ...SENT, leaveManualEdits: 'on' }],
        ['an unknown edit check', { ...SENT, editCheck: 'every5s' }],
    ])('refuses %s', (_, value) => {
        expect(parseSettings(value)).toBeInstanceOf(Error);
    });
});
