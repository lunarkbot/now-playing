import { convertFileSrc } from '@tauri-apps/api/core';
import { Check, Smile, X } from 'lucide-react';
import { useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { cn } from '@/lib/utils.ts';

import { isChosen, type Settings } from './settings.ts';
import {
    removeEmoji,
    setAllEmojiPicked,
    setEmojiPicked,
    setFixedEmoji,
} from './useSettings.ts';

/** The protocol Rust serves emoji pictures on: `SCHEME` in `src-tauri/src/emoji_pictures.rs`. */
const PICTURES = 'emoji';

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
    removable,
    onChosenChange,
}: {
    id: string;
    label: string;
    chosen: boolean;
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
                <EmojiPicture id={id} />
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
                    className="absolute -top-1.5 -left-1.5 flex size-[18px] items-center justify-center rounded-full border border-border bg-card text-muted-foreground opacity-0 outline-none group-focus-within:opacity-100 group-hover:opacity-100 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                    <X className="size-2.5" strokeWidth={3} />
                </button>
            )}
        </div>
    );
}

/** The emoji's picture, served by Rust; the stand-in shows until it loads, or if it cannot. */
function EmojiPicture({ id }: { id: string }) {
    // The id whose picture loaded: another id shows the stand-in until its own picture does.
    const [loaded, setLoaded] = useState<string | null>(null);
    const shown = loaded === id;
    return (
        <span className="relative flex size-9 items-center justify-center">
            {!shown && <Smile className="size-1/2" />}
            <img
                src={convertFileSrc(id, PICTURES)}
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
                    !shown && 'invisible',
                )}
            />
        </span>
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
