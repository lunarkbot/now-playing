import { invoke } from '@tauri-apps/api/core';
import { Check, Pause, Play, Power } from 'lucide-react';
import { useRef } from 'react';

import { AppMark, Bars } from '@/components/AppGlyph.tsx';
import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';
import { cn } from '@/lib/utils.ts';

import type { Player, ShownTrack, Snapshot, Status } from './snapshot.ts';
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
            className="flyout-surface flex w-[360px] flex-col gap-3 p-4"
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
            <footer className="-mx-1 flex justify-end border-t border-border pt-2">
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
    const paused = snapshot.status === 'paused';
    return (
        <>
            {snapshot.track === null ? (
                <p className="text-muted-foreground">Nothing is playing.</p>
            ) : (
                <TrackCard
                    track={snapshot.track}
                    bio={snapshot.bio}
                    restored={
                        snapshot.status === 'paused' ||
                        snapshot.status === 'idle'
                    }
                />
            )}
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
            {snapshot.players.length > 0 && (
                <Players players={snapshot.players} />
            )}
        </>
    );
}

function TrackCard({
    track,
    bio,
    restored,
}: {
    track: ShownTrack;
    bio: string | null;
    restored: boolean;
}) {
    return (
        <section className="flex flex-col gap-2.5 rounded-[8px] border border-border bg-well p-3">
            <div
                className={cn(
                    'flex min-w-0 items-center gap-3',
                    bio === null && 'opacity-55',
                )}
            >
                <div className="flex size-[52px] shrink-0 items-center justify-center rounded-[8px] bg-secondary text-primary-subtle-foreground">
                    <Bars size={26} />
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
            {bio !== null && <BioPreview bio={bio} />}
            {bio === null && restored && (
                <div className="flex min-h-7 items-center gap-2 border-t border-border pt-1.5 text-xs text-muted-foreground">
                    <Check className="size-3.5 shrink-0" />
                    <span>
                        Your own bio and emoji status are back in place.
                    </span>
                </div>
            )}
        </section>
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
            <div className="rounded-[6px] bg-secondary px-2.5 py-[7px] leading-[18px]">
                {bio}
            </div>
        </div>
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
