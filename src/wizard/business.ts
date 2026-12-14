import { invoke } from '@tauri-apps/api/core';

import { isRecord } from '@/lib/parse.ts';

import { parseTokenCheckError, type TokenCheckError } from './bot.ts';

/** The owner's Business connection as the step shows it: `BusinessCheck` in `setup.rs`. */
export interface BusinessCheck {
    readonly active: boolean;
    readonly canEditBio: boolean;
    /** The bot may act in the owner's chats; the step allows none of it. */
    readonly reachesChats: boolean;
    /** The bot may spend the owner's Stars or give away or convert their gifts; not allowed. */
    readonly movesStarsOrGifts: boolean;
    /** The step's check passes: active, the bio right, no chat access, nothing that moves Stars or gifts. */
    readonly ready: boolean;
}

/** The check in `value`, or an Error naming what is wrong with it. */
export function parseBusinessCheck(value: unknown): BusinessCheck | Error {
    if (!isRecord(value)) {
        return new Error('the Business check is not an object');
    }
    const { active, canEditBio, reachesChats, movesStarsOrGifts, ready } =
        value;
    if (
        typeof active !== 'boolean' ||
        typeof canEditBio !== 'boolean' ||
        typeof reachesChats !== 'boolean' ||
        typeof movesStarsOrGifts !== 'boolean' ||
        typeof ready !== 'boolean'
    ) {
        return new Error(
            'the Business check needs boolean active, canEditBio, reachesChats, movesStarsOrGifts and ready',
        );
    }
    return { active, canEditBio, reachesChats, movesStarsOrGifts, ready };
}

/**
 * Asks Telegram for the owner's Business connection as it is now. `retry`, for the user's own
 * click only, has the engine's failing reads try again at once.
 */
export async function checkBusiness(
    retry: boolean,
): Promise<BusinessCheck | TokenCheckError> {
    try {
        const check = parseBusinessCheck(
            await invoke('check_business', { retry }),
        );
        return check instanceof Error ? 'internal' : check;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}
