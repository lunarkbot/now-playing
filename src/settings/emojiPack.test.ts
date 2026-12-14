import { beforeEach, describe, expect, it, vi } from 'vitest';

import { findEmojiPack, isEmojiId, parseEmojiPack } from './emojiPack.ts';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

/** The JSON `emoji_packs.rs` sends. */
const SENT = { title: 'Music notes', emoji: ['111', '222'] };

describe('parseEmojiPack', () => {
    it('reads what Rust sends', () => {
        expect(parseEmojiPack(SENT)).toEqual(SENT);
    });

    it('refuses any other shape', () => {
        for (const value of [
            null,
            [],
            { emoji: [] },
            { title: 'A' },
            { title: 'A', emoji: [111] },
            { title: 'A', emoji: '111' },
        ]) {
            expect(parseEmojiPack(value), JSON.stringify(value)).toBeInstanceOf(
                Error,
            );
        }
    });
});

describe('isEmojiId', () => {
    it('tells an id from a link', () => {
        expect(isEmojiId(' 5368324170671202286 ')).toBe(true);
        expect(isEmojiId('https://t.me/addemoji/Notes')).toBe(false);
        expect(isEmojiId('Notes')).toBe(false);
        expect(isEmojiId('')).toBe(false);
    });
});

describe('findEmojiPack', () => {
    beforeEach(() => {
        invoke.mockReset();
    });

    it('asks Rust for the link and reads the pack', async () => {
        invoke.mockResolvedValue(SENT);
        expect(await findEmojiPack('link')).toEqual(SENT);
        expect(invoke).toHaveBeenCalledWith('find_emoji_pack', {
            link: 'link',
        });
    });

    it('gives why a pack could not be had', async () => {
        vi.spyOn(console, 'error').mockImplementation(() => undefined);
        invoke.mockRejectedValue('no pack goes by that link');
        expect(await findEmojiPack('link')).toBe('no pack goes by that link');
        invoke.mockResolvedValue({ title: 'A' });
        expect(await findEmojiPack('link')).toBe('the pack could not be read');
    });
});
