import { isRecord } from '@/lib/parse.ts';

/** What the app is doing. */
export type Status = 'broadcasting' | 'idle' | 'paused' | 'error';

/** What is wrong while the status is an error: `Problem` in `src-tauri/src/problem.rs`. */
export type Problem =
    | 'internal'
    | 'tokenRejected'
    | 'businessDisconnected'
    | 'noBioRight'
    | 'offline'
    | 'refused';

/** What a player is doing. */
export type PlayerState = 'playing' | 'paused' | 'idle';

/** A track and the player it is in. */
export interface ShownTrack {
    readonly title: string;
    /** Empty when the player reports none. */
    readonly artist: string;
    readonly player: string;
    /** Its player plays it now; the broadcast track stays shown a while after it stopped. */
    readonly playing: boolean;
}

/** The app's emoji status and when another emoji takes its place. */
export interface ShownEmojiStatus {
    readonly customEmojiId: string;
    /** In Unix seconds; `null` when the emoji stays for the session. */
    readonly nextPickAt: number | null;
}

/** An allowed player and what it is doing. */
export interface Player {
    readonly name: string;
    readonly state: PlayerState;
}

/** The engine as the windows show it: `Snapshot` in `src-tauri/src/snapshot.rs`. */
export interface Snapshot {
    readonly status: Status;
    /** The user paused broadcasting, whatever `status` shows above it. */
    readonly paused: boolean;
    /** The user's own bio and emoji status are in place. */
    readonly restored: boolean;
    /** What is wrong, while `status` is an error. */
    readonly problem: Problem | null;
    /** The track broadcast; else the one playing, or else one paused. */
    readonly track: ShownTrack | null;
    /** The text in the bio, while broadcasting. */
    readonly bio: string | null;
    /** The app's emoji status, while broadcasting with one set. */
    readonly emojiStatus: ShownEmojiStatus | null;
    readonly players: readonly Player[];
    /** Setup is not done: no bot token or no owner yet, so the engine waits. */
    readonly needsSetup: boolean;
}

const STATUSES: readonly Status[] = ['broadcasting', 'idle', 'paused', 'error'];
const PLAYER_STATES: readonly PlayerState[] = ['playing', 'paused', 'idle'];
const PROBLEMS: readonly Problem[] = [
    'internal',
    'tokenRejected',
    'businessDisconnected',
    'noBioRight',
    'offline',
    'refused',
];

function parseTrack(value: unknown): ShownTrack | null | Error {
    if (value === null) {
        return null;
    }
    if (!isRecord(value)) {
        return new Error('track is neither an object nor null');
    }
    const { title, artist, player, playing } = value;
    if (
        typeof title !== 'string' ||
        typeof artist !== 'string' ||
        typeof player !== 'string' ||
        typeof playing !== 'boolean'
    ) {
        return new Error(
            'track needs string title, artist and player, and boolean playing',
        );
    }
    return { title, artist, player, playing };
}

function parseEmojiStatus(value: unknown): ShownEmojiStatus | null | Error {
    if (value === null) {
        return null;
    }
    if (!isRecord(value)) {
        return new Error('emojiStatus is neither an object nor null');
    }
    const { customEmojiId, nextPickAt } = value;
    if (
        typeof customEmojiId !== 'string' ||
        (nextPickAt !== null && typeof nextPickAt !== 'number')
    ) {
        return new Error(
            'emojiStatus needs a string customEmojiId and a numeric or null nextPickAt',
        );
    }
    return { customEmojiId, nextPickAt };
}

function parsePlayer(value: unknown, index: number): Player | Error {
    if (!isRecord(value)) {
        return new Error(`players[${String(index)}] is not an object`);
    }
    const { name } = value;
    const state = PLAYER_STATES.find((known) => known === value['state']);
    if (typeof name !== 'string' || state === undefined) {
        return new Error(
            `players[${String(index)}] needs a string name and a known state`,
        );
    }
    return { name, state };
}

/** The snapshot in `value`, or an Error naming the part of it that is not one. */
export function parseSnapshot(value: unknown): Snapshot | Error {
    if (!isRecord(value)) {
        return new Error('the snapshot is not an object');
    }
    const status = STATUSES.find((known) => known === value['status']);
    if (status === undefined) {
        return new Error('status is not a known status');
    }
    const { paused, restored } = value;
    if (typeof paused !== 'boolean' || typeof restored !== 'boolean') {
        return new Error('paused and restored need to be booleans');
    }
    const rawProblem = value['problem'];
    const problem =
        rawProblem === null
            ? null
            : PROBLEMS.find((known) => known === rawProblem);
    if (problem === undefined) {
        return new Error('problem is neither a known problem nor null');
    }
    const track = parseTrack(value['track']);
    if (track instanceof Error) {
        return track;
    }
    const { bio } = value;
    if (bio !== null && typeof bio !== 'string') {
        return new Error('bio is neither a string nor null');
    }
    const emojiStatus = parseEmojiStatus(value['emojiStatus']);
    if (emojiStatus instanceof Error) {
        return emojiStatus;
    }
    const rawPlayers = value['players'];
    if (!Array.isArray(rawPlayers)) {
        return new Error('players is not an array');
    }
    const players: Player[] = [];
    for (const [index, raw] of rawPlayers.entries()) {
        const player = parsePlayer(raw, index);
        if (player instanceof Error) {
            return player;
        }
        players.push(player);
    }
    const { needsSetup } = value;
    if (typeof needsSetup !== 'boolean') {
        return new Error('needsSetup is not a boolean');
    }
    return {
        status,
        paused,
        restored,
        problem,
        track,
        bio,
        emojiStatus,
        players,
        needsSetup,
    };
}
