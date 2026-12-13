import { describe, expect, it } from 'vitest';

import { resolveScheme } from './useColorScheme.ts';

describe('resolveScheme', () => {
    it('follows Windows for the system theme', () => {
        expect(resolveScheme('system', true)).toBe('dark');
        expect(resolveScheme('system', false)).toBe('light');
    });

    it('keeps a picked theme whatever Windows uses', () => {
        expect(resolveScheme('light', true)).toBe('light');
        expect(resolveScheme('dark', false)).toBe('dark');
    });
});
