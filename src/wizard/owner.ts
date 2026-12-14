import { invoke } from '@tauri-apps/api/core';

import { isRecord } from '@/lib/parse.ts';
import { useLiveValue } from '@/lib/useLiveValue.ts';

import { parseTokenCheckError, type TokenCheckError } from './bot.ts';

/** Someone the Owner step shows: `Person` in `src-tauri/src/setup.rs`. */
export interface Person {
    readonly id: number;
    readonly name: string;
    /** Without the `@`. */
    readonly username: string | null;
}

/** What the Owner step shows: `OwnerStatus` in `src-tauri/src/setup.rs`. */
export interface OwnerStatus {
    /** The owner, once bound. */
    readonly owner: Person | null;
    /** Who sent `/start` last, while no owner is bound. */
    readonly candidate: Person | null;
    /** Why updates cannot be read, while they cannot. */
    readonly problem: TokenCheckError | null;
}

/** The event `src-tauri/src/commands/setup.rs` sends the status as. */
const OWNER_EVENT = 'owner';

/** The person in `value` (`field` names it in an error), or `null` for none. */
export function parsePerson(
    value: unknown,
    field: string,
): Person | null | Error {
    if (value === null) {
        return null;
    }
    if (!isRecord(value)) {
        return new Error(`${field} is neither an object nor null`);
    }
    const { id, name, username } = value;
    if (
        typeof id !== 'number' ||
        typeof name !== 'string' ||
        (username !== null && typeof username !== 'string')
    ) {
        return new Error(
            `${field} needs a numeric id, a string name and a string or null username`,
        );
    }
    return { id, name, username };
}

/** The status in `value`, or an Error naming the part of it that is not one. */
export function parseOwnerStatus(value: unknown): OwnerStatus | Error {
    if (!isRecord(value)) {
        return new Error('the owner status is not an object');
    }
    const owner = parsePerson(value['owner'], 'owner');
    if (owner instanceof Error) {
        return owner;
    }
    const candidate = parsePerson(value['candidate'], 'candidate');
    if (candidate instanceof Error) {
        return candidate;
    }
    const rawProblem = value['problem'];
    if (rawProblem !== null && typeof rawProblem !== 'string') {
        return new Error('problem is neither a string nor null');
    }
    const problem =
        rawProblem === null ? null : parseTokenCheckError(rawProblem);
    return { owner, candidate, problem };
}

// A failure to start the wait is shown as the status's problem: left out, the step would
// wait for a `/start` nothing reads.
async function watchOwner(): Promise<unknown> {
    try {
        return await invoke('watch_owner');
    } catch (error: unknown) {
        const failed: OwnerStatus = {
            owner: null,
            candidate: null,
            problem: parseTokenCheckError(error),
        };
        return failed;
    }
}

/** The Owner step's status, kept current; starts the wait for `/start` while no owner is bound. */
export function useOwnerStatus(): OwnerStatus | undefined {
    return useLiveValue(OWNER_EVENT, watchOwner, parseOwnerStatus);
}

/** "Yes, that's me": binds `id` as the owner; resolves to why not, or `null` once bound. */
export async function confirmOwner(
    id: number,
): Promise<TokenCheckError | null> {
    try {
        await invoke('confirm_owner', { id });
        return null;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}

/** "Not me": turns `id` down for the rest of the setup. */
export function rejectOwner(id: number): void {
    invoke('reject_owner', { id }).catch((error: unknown) => {
        console.error('reject_owner failed:', error);
    });
}

/** Opens the bot's page in the browser; resolves to why not, or `null`. */
export async function openBot(): Promise<TokenCheckError | null> {
    try {
        await invoke('open_bot');
        return null;
    } catch (error: unknown) {
        return parseTokenCheckError(error);
    }
}
