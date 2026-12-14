import { invoke } from '@tauri-apps/api/core';
import { useEffect, useState } from 'react';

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

/** How often the grant is asked for while a window shows it. */
const GRANT_POLL_MS = 2_000;

/** The grant as last known (`null` until first answered), and why it cannot be heard. */
export function useEmojiGrant(): {
    granted: boolean | null;
    problem: TokenCheckError | null;
} {
    const [granted, setGranted] = useState<boolean | null>(null);
    const [problem, setProblem] = useState<TokenCheckError | null>(null);
    useEffect(() => {
        let live = true;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const ask = () => {
            void emojiAccessGranted().then((answer) => {
                if (!live) {
                    return;
                }
                if (typeof answer === 'boolean') {
                    setGranted(answer);
                    setProblem(null);
                } else {
                    // A grant is answered before any failure: one that fails is no longer known.
                    setGranted(null);
                    setProblem(answer);
                }
                timer = setTimeout(ask, GRANT_POLL_MS);
            });
        };
        ask();
        return () => {
            live = false;
            clearTimeout(timer);
        };
    }, []);
    return { granted, problem };
}
