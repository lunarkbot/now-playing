import { invoke } from '@tauri-apps/api/core';

import { isRecord } from '@/lib/parse.ts';

/** The bot a token belongs to: `BotProfile` in `src-tauri/src/setup.rs`. */
export interface BotProfile {
    readonly name: string;
    /** Without the `@`. */
    readonly username: string | null;
}

/** Why a token was not taken: `TokenCheckError` in `src-tauri/src/setup.rs`. */
export type TokenCheckError =
    'notAToken' | 'rejected' | 'offline' | 'refused' | 'internal';

/** What a check of a token came to. */
export type TokenCheck =
    | { readonly kind: 'found'; readonly bot: BotProfile }
    | { readonly kind: 'failed'; readonly error: TokenCheckError };

/** What the wizard says for each reason. */
export const FAILURES: Record<TokenCheckError, string> = {
    notAToken: 'Not a bot token',
    rejected: "Telegram doesn't know this token",
    offline: "Telegram can't be reached",
    refused: 'Telegram refused the check. Trying again shortly.',
    internal: 'Something went wrong',
};

const ERRORS: readonly TokenCheckError[] = [
    'notAToken',
    'rejected',
    'offline',
    'refused',
    'internal',
];

/** The bot in `value`, or an Error naming what is wrong with it. */
export function parseBotProfile(value: unknown): BotProfile | Error {
    if (!isRecord(value)) {
        return new Error('the bot is not an object');
    }
    const { name, username } = value;
    if (
        typeof name !== 'string' ||
        (username !== null && typeof username !== 'string')
    ) {
        return new Error(
            'the bot needs a string name and a string or null username',
        );
    }
    return { name, username };
}

/** The reason a command gave for not taking a token; anything unknown is `internal`. */
export function parseTokenCheckError(value: unknown): TokenCheckError {
    return ERRORS.find((known) => known === value) ?? 'internal';
}

/** How the wizard names a bot: by its username, or by its name without one. */
export function botHandle(bot: BotProfile): string {
    return bot.username === null ? bot.name : `@${bot.username}`;
}

async function settle(call: Promise<unknown>): Promise<TokenCheck> {
    try {
        const bot = parseBotProfile(await call);
        return bot instanceof Error
            ? { kind: 'failed', error: 'internal' }
            : { kind: 'found', bot };
    } catch (error: unknown) {
        return { kind: 'failed', error: parseTokenCheckError(error) };
    }
}

/** Asks Telegram which bot `token` belongs to; nothing is stored. */
export function checkToken(token: string): Promise<TokenCheck> {
    return settle(invoke('check_token', { token }));
}

/** Checks `token` once more, stores it and has an engine waiting for setup try to start. */
export function saveToken(token: string): Promise<TokenCheck> {
    return settle(invoke('save_token', { token }));
}

/** The bot of the stored token; `null` when none is stored. */
export async function storedBot(): Promise<TokenCheck | null> {
    try {
        const value = await invoke('stored_bot');
        return value === null ? null : await settle(Promise.resolve(value));
    } catch (error: unknown) {
        return { kind: 'failed', error: parseTokenCheckError(error) };
    }
}
