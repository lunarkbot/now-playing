import { invoke } from '@tauri-apps/api/core';

import { parseTokenCheckError, type TokenCheckError } from './bot.ts';

/**
 * Has the bot send the owner the button that opens the Mini App, and opens the chat with the
 * bot; resolves to `null`, or to why it could not.
 */
export async function requestEmojiAccess(): Promise<TokenCheckError | null> {
    try {
        await invoke('request_emoji_access');
        return null;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}

/** Whether the owner allowed the bot to set their emoji status, as the app last heard. */
export async function emojiAccessGranted(): Promise<boolean | TokenCheckError> {
    try {
        const granted: unknown = await invoke('emoji_access_granted');
        return typeof granted === 'boolean' ? granted : 'internal';
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}
