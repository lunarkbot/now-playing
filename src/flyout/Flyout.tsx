import { invoke } from '@tauri-apps/api/core';
import {
    Check,
    CircleAlert,
    Copy,
    Info,
    Pause,
    Play,
    Power,
    RotateCw,
    SlidersHorizontal,
    Smile,
    Wand,
} from 'lucide-react';
import { type ReactNode, useEffect, useRef, useState } from 'react';

import { AppMark } from '@/components/AppGlyph.tsx';
import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';
import { cn } from '@/lib/utils.ts';
import { useWindowFocused } from '@/lib/useWindowFocused.ts';

import { pictureUrl } from '@/settings/emojiFiles.ts';

import { copyText } from './copyText.ts';
import { PlayingBars } from './PlayingBars.tsx';
import type {
    Player,
    Problem,
    ShownEmojiStatus,
    ShownTrack,
    Snapshot,
    Status,
} from './snapshot.ts';
import { useFitWindow } from './useFitWindow.ts';
import { useSnapshot } from './useSnapshot.ts';

/** Telegram's bio limit, in the UTF-16 code units a JS string's length counts. */
const BIO_LIMIT = 140;

const STATUS_PILLS: Record<
    Status,
    { label: string; tone: 'ok' | 'neutral' | 'error' }
> = {
    broadcasting: { label: 'Broadcasting', tone: 'ok' },
    idle: { label: 'Idle', tone: 'neutral' },
    paused: { label: 'Paused', tone: 'neutral' },
    error: { label: 'Error', tone: 'error' },
};

/** How long the copy button shows its check mark. */
const COPIED_FOR_MS = 1500;

/** The words for each problem; `unreachable` when it keeps the bot out of reach. */
const PROBLEMS: Record<
    Problem,
    { title: string; detail: string; unreachable: boolean }
> = {
    tokenRejected: {
        title: "Can't reach your bot",
        detail: 'Telegram rejected the token. It may have been revoked in BotFather.',
        unreachable: true,
    },
    offline: {
        title: "Can't reach your bot",
        detail: "Telegram can't be reached. Check your internet connection.",
        unreachable: true,
    },
    refused: {
        title: "Can't reach your bot",
        detail: 'Telegram refused the last change. The app keeps trying.',
        unreachable: true,
    },
    businessDisconnected: {
        title: "Can't change your bio",
        detail: 'The bot is disconnected in Telegram Business. Connect it again in Telegram Business › Chatbots.',
        unreachable: false,
    },
    noBioRight: {
        title: "Can't change your bio",
        detail: 'The bot may not edit your bio. Allow it in Telegram Business › Chatbots.',
        unreachable: false,
    },
    internal: {
        title: 'Something went wrong',
        detail: 'The app could not read or save its own data, or the media controls of Windows.',
        unreachable: false,
    },
};

const PLAYER_STATES: Record<Player['state'], string> = {
    playing: 'Playing',
    paused: 'Paused',
    idle: 'Idle',
};

function reportFailure(command: string) {
    return (error: unknown) => {
        console.error(`${command} failed:`, error);
    };
}

/** The tray flyout: the track, what goes into the bio, the players, and the controls. */
export function Flyout() {
    const root = useRef<HTMLDivElement>(null);
    useFitWindow(root);
    const snapshot = useSnapshot();

    return (
        <div
            ref={root}
            className="flyout-surface flex w-[360px] flex-col gap-3 p-4 select-none"
        >
            <header className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                    <AppMark size={20} />
                    <span className="font-semibold">Now Playing Status</span>
                </div>
                {snapshot !== undefined && (
                    <Pill tone={STATUS_PILLS[snapshot.status].tone}>
                        {STATUS_PILLS[snapshot.status].label}
                    </Pill>
                )}
            </header>
            {snapshot !== undefined && <Body snapshot={snapshot} />}
            <footer className="-mx-1 flex justify-between border-t border-border pt-2">
                <Button
                    variant="ghost"
                    onClick={() => {
                        invoke('open_settings').catch(
                            reportFailure('open_settings'),
                        );
                    }}
                >
                    <SlidersHorizontal />
                    Settings
                </Button>
                <Button
                    variant="ghost"
                    onClick={() => {
                        invoke('quit').catch(reportFailure('quit'));
                    }}
                >
                    <Power />
                    Quit
                </Button>
            </footer>
        </div>
    );
}

function Body({ snapshot }: { snapshot: Snapshot }) {
    const { paused, problem } = snapshot;
    const failing = snapshot.status === 'error';
    return (
        <>
            {problem !== null && <ProblemAlert problem={problem} />}
            {snapshot.track === null ? (
                <p className="text-muted-foreground">Nothing is playing.</p>
            ) : (
                <TrackCard
                    track={snapshot.track}
                    bio={snapshot.bio}
                    emojiStatus={snapshot.emojiStatus}
                    note={
                        failing
                            ? problem !== null && PROBLEMS[problem].unreachable
                                ? 'unreachable'
                                : null
                            : snapshot.restored
                              ? 'restored'
                              : null
                    }
                />
            )}
            {snapshot.needsSetup ? (
                <Button
                    variant="primary"
                    size="lg"
                    className="w-full"
                    onClick={() => {
                        invoke('open_setup').catch(reportFailure('open_setup'));
                    }}
                >
                    <Wand />
                    Set up
                </Button>
            ) : failing ? (
                <Button
                    size="lg"
                    className="w-full"
                    onClick={() => {
                        invoke('retry').catch(reportFailure('retry'));
                    }}
                >
                    <RotateCw />
                    Try again
                </Button>
            ) : (
                <Button
                    variant={paused ? 'primary' : 'outline'}
                    size="lg"
                    className="w-full"
                    onClick={() => {
                        invoke('set_broadcasting_paused', {
                            paused: !paused,
                        }).catch(reportFailure('set_broadcasting_paused'));
                    }}
                >
                    {paused ? <Play className="fill-current" /> : <Pause />}
                    {paused ? 'Resume broadcasting' : 'Pause broadcasting'}
                </Button>
            )}
            {snapshot.players.length > 0 && (
                <Players players={snapshot.players} />
            )}
        </>
    );
}

function ProblemAlert({ problem }: { problem: Problem }) {
    const { title, detail } = PROBLEMS[problem];
    return (
        <div
            role="alert"
            className="flex items-start gap-2.5 rounded-[8px] bg-error-subtle px-3 py-2.5 text-error-subtle-foreground"
        >
            <CircleAlert className="size-4 shrink-0" />
            <div className="flex flex-col gap-0.5">
                <span className="font-semibold">{title}</span>
                <span className="text-xs leading-[17px]">{detail}</span>
            </div>
        </div>
    );
}

function TrackCard({
    track,
    bio,
    emojiStatus,
    note,
}: {
    track: ShownTrack;
    bio: string | null;
    emojiStatus: ShownEmojiStatus | null;
    /** The line under the track when nothing is broadcast. */
    note: 'restored' | 'unreachable' | null;
}) {
    return (
        <section className="flex flex-col gap-2.5 rounded-[8px] border border-border bg-well p-3">
            <div className="flex items-center gap-2">
                <TrackSummary
                    track={track}
                    dimmed={bio === null}
                    live={bio !== null && track.playing}
                />
                <CopyButton text={copyText(track)} />
            </div>
            {bio !== null && <BioPreview bio={bio} />}
            {bio !== null && emojiStatus !== null && (
                <EmojiStatusLine status={emojiStatus} />
            )}
            {bio === null && note === 'restored' && (
                <Note icon={<Check className="size-3.5 shrink-0" />}>
                    Your own bio and emoji status are back in place.
                </Note>
            )}
            {bio === null && note === 'unreachable' && (
                <Note icon={<Info className="size-3.5 shrink-0" />}>
                    Nothing is being sent until the bot is reachable.
                </Note>
            )}
        </section>
    );
}

function Note({ icon, children }: { icon: ReactNode; children: ReactNode }) {
    return (
        <div className="flex min-h-7 items-center gap-2 border-t border-border pt-1.5 text-xs text-muted-foreground">
            {icon}
            <span>{children}</span>
        </div>
    );
}

/** Puts `text` on the clipboard; a check mark and "Copied" answer for a moment. */
function CopyButton({ text }: { text: string }) {
    // A new object per click restarts the timer; the text keeps "Copied" off another track.
    const [lastCopy, setLastCopy] = useState<{ text: string } | null>(null);
    const copied = lastCopy?.text === text;

    useEffect(() => {
        if (lastCopy === null) {
            return;
        }
        const timer = setTimeout(() => {
            setLastCopy(null);
        }, COPIED_FOR_MS);
        return () => {
            clearTimeout(timer);
        };
    }, [lastCopy]);

    return (
        <button
            type="button"
            aria-label={copied ? 'Copied' : 'Copy artist and title'}
            title={copied ? undefined : 'Copy artist and title'}
            className={cn(
                'relative flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring',
                copied &&
                    'bg-accent text-primary-subtle-foreground hover:text-primary-subtle-foreground',
            )}
            onClick={() => {
                navigator.clipboard
                    .writeText(text)
                    .then(() => {
                        setLastCopy({ text });
                    })
                    .catch((error: unknown) => {
                        console.error('Could not copy the track:', error);
                    });
            }}
        >
            {copied ? (
                <Check className="size-4" strokeWidth={2.5} />
            ) : (
                <Copy className="size-4" />
            )}
            {copied && (
                <span
                    role="status"
                    className="absolute right-[-4px] bottom-[calc(100%+6px)] rounded-[6px] bg-foreground px-2 py-1 text-[11.5px] leading-4 font-medium whitespace-nowrap text-background"
                >
                    Copied
                </span>
            )}
        </button>
    );
}

function TrackSummary({
    track,
    dimmed,
    live,
}: {
    track: ShownTrack;
    dimmed: boolean;
    /** Broadcast and playing: the bars move. */
    live: boolean;
}) {
    return (
        <div
            className={cn(
                'flex min-w-0 flex-1 items-center gap-3',
                dimmed && 'opacity-55',
            )}
        >
            <div className="flex size-[52px] shrink-0 items-center justify-center rounded-[8px] bg-secondary">
                <PlayingBars live={live} size={26} />
            </div>
            <div className="flex min-w-0 flex-1 flex-col gap-px">
                <span className="truncate text-[14px] font-semibold">
                    {track.title}
                </span>
                {track.artist !== '' && (
                    <span className="truncate text-muted-foreground">
                        {track.artist}
                    </span>
                )}
                <span className="text-xs text-muted-foreground">
                    from {track.player}
                </span>
            </div>
        </div>
    );
}

function BioPreview({ bio }: { bio: string }) {
    return (
        <div className="flex flex-col gap-1.5 border-t border-border pt-2">
            <div className="flex justify-between text-xs text-muted-foreground">
                <span>Bio</span>
                <span className="tabular-nums">
                    {bio.length}/{BIO_LIMIT}
                </span>
            </div>
            <div className="rounded-[6px] bg-secondary px-2.5 py-[7px] leading-[18px] wrap-break-word">
                {bio}
            </div>
        </div>
    );
}

/** The app's emoji status, and when the next one is picked in Every N minutes. */
function EmojiStatusLine({ status }: { status: ShownEmojiStatus }) {
    const next =
        status.nextPickAt === null
            ? null
            : new Date(status.nextPickAt * 1000).toLocaleTimeString([], {
                  hour: '2-digit',
                  minute: '2-digit',
              });
    return (
        <div className="flex items-center justify-between text-xs text-muted-foreground">
            <span>Emoji status</span>
            <span className="flex items-center gap-1.5">
                <EmojiStill id={status.customEmojiId} />
                {next !== null && (
                    <span className="text-foreground tabular-nums">
                        next at {next}
                    </span>
                )}
            </span>
        </div>
    );
}

/**
 * The emoji's still picture; the stand-in tile until it loads, or if it cannot. A picture
 * that failed is asked for again the next time the flyout opens: the failure may have passed.
 */
function EmojiStill({ id }: { id: string }) {
    // The ids whose picture loaded and failed: another id starts over.
    const [loaded, setLoaded] = useState<string | null>(null);
    const [failed, setFailed] = useState<string | null>(null);
    const focused = useWindowFocused();
    const shown = loaded === id;
    return (
        <span
            title={id}
            className={cn(
                'relative flex size-[22px] items-center justify-center rounded-[5px]',
                !shown && 'bg-primary-subtle text-primary-subtle-foreground',
            )}
        >
            {!shown && <Smile className="size-3.5" />}
            {(focused || failed !== id) && (
                <img
                    src={pictureUrl(id)}
                    alt=""
                    draggable={false}
                    onLoad={() => {
                        setLoaded(id);
                        setFailed(null);
                    }}
                    onError={() => {
                        setLoaded(null);
                        setFailed(id);
                    }}
                    className={cn(
                        'absolute inset-0 size-full',
                        !shown && 'invisible',
                    )}
                />
            )}
        </span>
    );
}

function Players({ players }: { players: readonly Player[] }) {
    return (
        <section className="flex flex-col gap-0.5">
            <span className="pb-0.5 text-xs font-medium text-muted-foreground">
                Players
            </span>
            {players.map((player, index) => (
                <div
                    // Two sessions of one player share a name: the order tells them apart.
                    key={`${String(index)}:${player.name}`}
                    className="flex h-8 items-center gap-2.5"
                >
                    <span
                        className={cn(
                            'size-1.5 shrink-0 rounded-full',
                            player.state === 'playing'
                                ? 'bg-primary-line'
                                : 'bg-input',
                        )}
                    />
                    <span className="min-w-0 flex-1 truncate">
                        {player.name}
                    </span>
                    <span
                        className={cn(
                            'text-xs',
                            player.state === 'playing'
                                ? 'font-medium text-primary-subtle-foreground'
                                : 'text-muted-foreground',
                        )}
                    >
                        {PLAYER_STATES[player.state]}
                    </span>
                </div>
            ))}
        </section>
    );
}
