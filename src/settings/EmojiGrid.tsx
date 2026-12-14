import type { AnimationItem } from 'lottie-web/build/player/lottie_light';
import { Check, Smile, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { useInView } from '@/lib/useInView.ts';
import { useReducedMotion } from '@/lib/useReducedMotion.ts';
import { cn } from '@/lib/utils.ts';

import {
    type EmojiAnimation,
    loadAnimation,
    pictureUrl,
} from './emojiFiles.ts';
import type { EmojiPack } from './emojiPack.ts';
import { isChosen, type Settings } from './settings.ts';
import {
    addEmoji,
    addEmojiList,
    removeEmoji,
    setAllEmojiPicked,
    setEmojiPicked,
    setFixedEmoji,
} from './useSettings.ts';

/**
 * The emoji set as tiles: a click chooses an emoji, another click leaves it out. With
 * `removable`, a tile offers to take its emoji out of the set.
 */
export function EmojiGrid({
    settings,
    removable,
}: {
    settings: Settings;
    removable: boolean;
}) {
    const fixed = settings.emojiMode === 'fixed';
    // Windows' "Animation effects" off: every tile shows its still picture.
    const still = useReducedMotion();
    return (
        <div
            role="group"
            aria-label="Emoji set"
            className="flex flex-wrap gap-3"
        >
            {settings.emojiSet.map((emoji) => (
                <EmojiTile
                    key={emoji.id}
                    id={emoji.id}
                    label={
                        fixed
                            ? `Use emoji ${emoji.id}`
                            : `Pick emoji ${emoji.id}`
                    }
                    chosen={isChosen(settings, emoji.id, emoji.picked)}
                    moves={!still}
                    removable={removable}
                    onChosenChange={(on) => {
                        if (fixed) {
                            setFixedEmoji(emoji.id, on);
                        } else {
                            setEmojiPicked(emoji.id, on);
                        }
                    }}
                />
            ))}
        </div>
    );
}

function EmojiTile({
    id,
    label,
    chosen,
    moves,
    removable,
    onChosenChange,
}: {
    id: string;
    label: string;
    chosen: boolean;
    moves: boolean;
    removable: boolean;
    onChosenChange: (chosen: boolean) => void;
}) {
    return (
        <div className="group relative">
            <button
                type="button"
                role="checkbox"
                aria-checked={chosen}
                aria-label={label}
                title={id}
                onClick={() => {
                    onChosenChange(!chosen);
                }}
                className={cn(
                    'flex size-14 items-center justify-center rounded-[12px] outline-none focus-visible:ring-2 focus-visible:ring-ring',
                    chosen
                        ? 'border-2 border-primary-line bg-primary-subtle text-primary-subtle-foreground'
                        : 'border border-border bg-secondary text-foreground hover:bg-accent',
                )}
            >
                <EmojiPicture id={id} moves={moves} />
            </button>
            {chosen && (
                <span className="pointer-events-none absolute -top-1.5 -right-1.5 flex size-[18px] items-center justify-center rounded-full border-2 border-layer bg-primary text-primary-foreground">
                    <Check className="size-2.5" strokeWidth={3.5} />
                </span>
            )}
            {removable && (
                <button
                    type="button"
                    aria-label={`Remove emoji ${id}`}
                    title="Remove"
                    onClick={() => {
                        removeEmoji(id);
                    }}
                    className="absolute -top-1.5 -left-1.5 flex size-[18px] items-center justify-center rounded-full border border-border bg-card text-muted-foreground opacity-0 outline-none group-hover:opacity-100 group-has-[:focus-visible]:opacity-100 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                    <X className="size-2.5" strokeWidth={3} />
                </button>
            )}
        </div>
    );
}

/**
 * The emoji as it moves, else its picture; the stand-in shows until either is drawn. Each
 * costs Telegram calls the first time, and a player costs CPU: the picture loads once the tile
 * comes on screen, and the animation plays only while it is there.
 */
function EmojiPicture({ id, moves }: { id: string; moves: boolean }) {
    const box = useRef<HTMLSpanElement>(null);
    const view = useInView(box);
    // The id whose picture loaded, and whose animation is drawn: another id starts over, and a
    // player that stops or fails sets it back, so the picture shows again.
    const [loaded, setLoaded] = useState<string | null>(null);
    const [drawn, setDrawn] = useState<string | null>(null);
    const animation = useAnimation(id, moves && view.now);
    const moving = animation !== null && drawn === id;
    const shown = moving || loaded === id;
    return (
        <span
            ref={box}
            className="relative flex size-9 items-center justify-center"
        >
            {!shown && <Smile className="size-1/2" />}
            {view.ever && (
                <img
                    src={pictureUrl(id)}
                    alt=""
                    draggable={false}
                    onLoad={() => {
                        setLoaded(id);
                    }}
                    onError={() => {
                        setLoaded(null);
                    }}
                    className={cn(
                        'absolute inset-0 size-full',
                        (moving || loaded !== id) && 'invisible',
                    )}
                />
            )}
            {animation?.kind === 'video' && (
                <VideoPlayer
                    key={id}
                    id={id}
                    video={animation.video}
                    onDrawn={setDrawn}
                />
            )}
            {animation?.kind === 'lottie' && (
                <LottiePlayer
                    key={id}
                    id={id}
                    data={animation.data}
                    onDrawn={setDrawn}
                />
            )}
        </span>
    );
}

/**
 * The animation of emoji `id` once loaded; `null` until then, for one that does not move,
 * and while `wanted` is off, which loads none. One already loaded is not loaded again.
 */
function useAnimation(id: string, wanted: boolean): EmojiAnimation | null {
    const [found, setFound] = useState<{
        id: string;
        animation: EmojiAnimation | null;
    } | null>(null);
    const known = found?.id === id;
    useEffect(() => {
        if (!wanted || known) {
            return;
        }
        let live = true;
        void loadAnimation(id).then((animation) => {
            if (live) {
                setFound({ id, animation });
            }
        });
        return () => {
            live = false;
        };
    }, [id, wanted, known]);
    return wanted && known ? found.animation : null;
}

/** What a player reports: the id once its first frame is drawn, `null` once it is not. */
type OnDrawn = (id: string | null) => void;

/** Plays a video from memory, looping. */
function VideoPlayer({
    id,
    video,
    onDrawn,
}: {
    id: string;
    video: Blob;
    onDrawn: OnDrawn;
}) {
    const element = useRef<HTMLVideoElement>(null);
    useEffect(() => {
        const player = element.current;
        if (player === null) {
            return;
        }
        const url = URL.createObjectURL(video);
        player.src = url;
        return () => {
            player.removeAttribute('src');
            URL.revokeObjectURL(url);
            onDrawn(null);
        };
    }, [video, onDrawn]);
    return (
        <video
            ref={element}
            autoPlay
            loop
            muted
            playsInline
            onPlaying={() => {
                onDrawn(id);
            }}
            onError={() => {
                onDrawn(null);
            }}
            className="absolute inset-0 size-full"
        />
    );
}

/** Plays a Lottie animation; the player loads with the first one shown. */
function LottiePlayer({
    id,
    data,
    onDrawn,
}: {
    id: string;
    data: Record<string, unknown>;
    onDrawn: OnDrawn;
}) {
    const box = useRef<HTMLSpanElement>(null);
    useEffect(() => {
        let player: AnimationItem | null = null;
        let live = true;
        import('lottie-web/build/player/lottie_light')
            .then(({ default: lottie }) => {
                const container = box.current;
                if (!live || container === null) {
                    return;
                }
                const opened = lottie.loadAnimation({
                    container,
                    renderer: 'svg',
                    loop: true,
                    autoplay: true,
                    animationData: data,
                });
                player = opened;
                const failed = () => {
                    onDrawn(null);
                };
                opened.addEventListener('data_failed', failed);
                opened.addEventListener('error', failed);
                if (opened.isLoaded) {
                    onDrawn(id);
                } else {
                    opened.addEventListener('DOMLoaded', () => {
                        onDrawn(id);
                    });
                }
            })
            .catch((error: unknown) => {
                // The picture stays.
                console.error(`Could not play emoji ${id}:`, error);
            });
        return () => {
            live = false;
            player?.destroy();
            onDrawn(null);
        };
    }, [id, data, onDrawn]);
    return <span ref={box} className="absolute inset-0 size-full" />;
}

/**
 * A pack's emoji to take into the set: a tile is chosen while its emoji is in the set, and a
 * click adds or removes it. Still: a pack is a look through, and may hold a couple of hundred.
 */
export function EmojiPackView({
    pack,
    settings,
    onClose,
}: {
    pack: EmojiPack;
    settings: Settings;
    onClose: () => void;
}) {
    const inSet = new Set(settings.emojiSet.map((emoji) => emoji.id));
    const missing = pack.emoji.filter((id) => !inSet.has(id));
    return (
        <div className="flex flex-col gap-2">
            <div className="flex h-8 items-center justify-between gap-2">
                <div className="flex min-w-0 items-baseline gap-2">
                    <span className="truncate font-medium">{pack.title}</span>
                    <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
                        {pack.emoji.length} emoji
                    </span>
                </div>
                <div className="flex shrink-0 gap-1">
                    <Button
                        variant="ghost"
                        disabled={missing.length === 0}
                        onClick={() => {
                            addEmojiList(missing);
                        }}
                    >
                        Add all
                    </Button>
                    <Button
                        variant="ghost"
                        aria-label="Close the pack"
                        title="Close"
                        className="px-2"
                        onClick={onClose}
                    >
                        <X />
                    </Button>
                </div>
            </div>
            {pack.emoji.length === 0 ? (
                <p className="text-xs text-muted-foreground">
                    This pack has no emoji.
                </p>
            ) : (
                <div
                    role="group"
                    aria-label={`Emoji of ${pack.title}`}
                    className="flex max-h-[296px] flex-wrap gap-3 overflow-y-auto p-1.5"
                >
                    {pack.emoji.map((id) => (
                        <EmojiTile
                            key={id}
                            id={id}
                            label={`Add emoji ${id} to the set`}
                            chosen={inSet.has(id)}
                            moves={false}
                            removable={false}
                            onChosenChange={(on) => {
                                if (on) {
                                    void addEmoji(id);
                                } else {
                                    removeEmoji(id);
                                }
                            }}
                        />
                    ))}
                </div>
            )}
        </div>
    );
}

/** "Select all" and "Clear all", for the random modes. */
export function PickAll({ settings }: { settings: Settings }) {
    const set = settings.emojiSet;
    return (
        <div className="flex gap-1">
            <Button
                variant="ghost"
                disabled={set.every((emoji) => emoji.picked)}
                onClick={() => {
                    setAllEmojiPicked(true);
                }}
            >
                Select all
            </Button>
            <Button
                variant="ghost"
                disabled={!set.some((emoji) => emoji.picked)}
                onClick={() => {
                    setAllEmojiPicked(false);
                }}
            >
                Clear all
            </Button>
        </div>
    );
}
