import { invoke } from '@tauri-apps/api/core';

import { parseTokenCheckError, type TokenCheckError } from '@/wizard/bot.ts';
import { parsePerson, type Person } from '@/wizard/owner.ts';

/** The owner bound to the stored token's bot, `null` while none is, or why it is not known. */
export async function boundOwner(): Promise<Person | null | TokenCheckError> {
    try {
        const owner = parsePerson(await invoke('bound_owner'), 'owner');
        return owner instanceof Error ? 'internal' : owner;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}

/**
 * Puts the user's own bio and emoji status back, then forgets the token and the owner;
 * resolves to `null`, or to why it could not (the token is kept then).
 */
export async function forgetToken(): Promise<TokenCheckError | null> {
    try {
        await invoke('forget_token');
        return null;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}

/** Opens the setup wizard, where another token replaces the stored one. */
export function openSetup(): void {
    invoke('open_setup').catch((error: unknown) => {
        console.error('open_setup failed:', error);
    });
}
