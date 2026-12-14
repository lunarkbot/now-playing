import { invoke } from '@tauri-apps/api/core';

import { isRecord } from '@/lib/parse.ts';

/** A pack of custom emoji, as `emoji_packs.rs` sends it. */
export interface EmojiPack {
    readonly title: string;
    /** The ids of its custom emoji, in the pack's order. */
    readonly emoji: readonly string[];
}

/** Reads a pack sent across the bridge. */
export function parseEmojiPack(value: unknown): EmojiPack | Error {
    if (!isRecord(value)) {
        return new Error('the pack is not an object');
    }
    const { title, emoji } = value;
    if (typeof title !== 'string') {
        return new Error('the pack has no title');
    }
    if (
        !Array.isArray(emoji) ||
        !emoji.every((id): id is string => typeof id === 'string')
    ) {
        return new Error('the pack emoji are not a list of ids');
    }
    return { title, emoji };
}

/** Whether `text` is an emoji id rather than a pack link: digits, and the spaces a paste brings. */
export function isEmojiId(text: string): boolean {
    return /^\s*\d+\s*$/.test(text);
}

/** The pack `link` points at; resolves to it, or to why it could not be had. */
export function findEmojiPack(link: string): Promise<EmojiPack | string> {
    return invoke('find_emoji_pack', { link }).then(
        (found) => {
            const pack = parseEmojiPack(found);
            if (pack instanceof Error) {
                console.error(`Ignored the pack: ${pack.message}`);
                return 'the pack could not be read';
            }
            return pack;
        },
        (error: unknown) => {
            console.error('Could not find the pack:', error);
            // A refused command's error is the message `PackError` serializes to.
            return typeof error === 'string'
                ? error
                : 'the pack could not be found';
        },
    );
}
