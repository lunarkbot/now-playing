import { Info, Plus, Smile, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { SegmentedControl } from '@/components/ui/segmented-control.tsx';
import { Switch } from '@/components/ui/switch.tsx';

import { Row, Section } from './layout.tsx';
import {
    EMOJI_INTERVALS,
    type EmojiMode,
    type SetEmoji,
    type Settings,
} from './settings.ts';
import {
    addEmoji,
    removeEmoji,
    saveSettings,
    setEmojiPicked,
    setFixedEmoji,
} from './useSettings.ts';

const MODES: readonly { value: EmojiMode; label: string }[] = [
    { value: 'eachSession', label: 'Each session' },
    { value: 'everyN', label: 'Every N minutes' },
    { value: 'fixed', label: 'Fixed' },
];

const MODE_DESCRIPTIONS: Record<EmojiMode, string> = {
    eachSession:
        'A random emoji from your set when music starts. Pausing ends the session: your own status comes back.',
    everyN: 'A random emoji from your set, picked again at the interval below while music plays.',
    fixed: 'The one emoji you choose, every time music plays.',
};

/** The Emoji status tab: how the emoji is chosen, and the set it is chosen from. */
export function EmojiStatus({ settings }: { settings: Settings }) {
    const fixed = settings.emojiMode === 'fixed';
    const nonePicked = !settings.emojiSet.some((emoji) => emoji.picked);
    return (
        <>
            <h1 className="text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
                Emoji status
            </h1>
            <Section title="Emoji mode">
                <Row
                    label="Mode"
                    description={MODE_DESCRIPTIONS[settings.emojiMode]}
                >
                    <SegmentedControl
                        label="Emoji mode"
                        value={settings.emojiMode}
                        options={MODES}
                        onValueChange={(emojiMode) => {
                            void saveSettings({ emojiMode });
                        }}
                    />
                </Row>
                {settings.emojiMode === 'everyN' && (
                    <Row
                        label="Pick a new emoji every"
                        description="Choose 5, 10, 15, 30 or 60 minutes."
                    >
                        <select
                            aria-label="Interval"
                            value={settings.emojiInterval}
                            onChange={(event) => {
                                void saveSettings({
                                    emojiInterval: Number(event.target.value),
                                });
                            }}
                            className="h-9 w-[180px] rounded-md border border-input bg-card px-3 text-foreground outline-none focus-visible:border-primary-line"
                        >
                            {EMOJI_INTERVALS.map((minutes) => (
                                <option key={minutes} value={minutes}>
                                    {minutes} minutes
                                </option>
                            ))}
                        </select>
                    </Row>
                )}
            </Section>
            <section className="flex flex-col gap-2">
                <h2 className="text-[14px] font-semibold">Emoji set</h2>
                <div className="rounded-lg border border-border bg-card">
                    {settings.emojiSet.map((emoji) => (
                        <EmojiRow
                            key={emoji.id}
                            emoji={emoji}
                            fixed={fixed}
                            chosen={
                                fixed
                                    ? settings.fixedEmoji === emoji.id
                                    : emoji.picked
                            }
                        />
                    ))}
                    <AddEmoji />
                </div>
                {(fixed || nonePicked) && (
                    <div className="flex items-start gap-2 px-0.5 text-xs text-muted-foreground">
                        <Info className="mt-px size-3.5 shrink-0" />
                        <span>
                            {fixed
                                ? 'Choose one. With none chosen, your own emoji status is left untouched.'
                                : 'Pick at least one. With none picked, your own emoji status is left untouched.'}
                        </span>
                    </div>
                )}
            </section>
        </>
    );
}

/** An emoji of the set: its id, whether the current mode uses it, and its remove action. */
function EmojiRow({
    emoji,
    fixed,
    chosen,
}: {
    emoji: SetEmoji;
    fixed: boolean;
    chosen: boolean;
}) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-[8px] bg-secondary text-primary-subtle-foreground">
                <Smile className="size-[18px]" />
            </span>
            <span className="min-w-0 flex-1 truncate font-mono text-[13px]">
                {emoji.id}
            </span>
            <div className="flex items-center gap-2.5">
                <Switch
                    label={
                        fixed
                            ? `Use emoji ${emoji.id}`
                            : `Pick emoji ${emoji.id}`
                    }
                    checked={chosen}
                    onCheckedChange={(on) => {
                        if (fixed) {
                            setFixedEmoji(emoji.id, on);
                        } else {
                            setEmojiPicked(emoji.id, on);
                        }
                    }}
                />
                <button
                    type="button"
                    aria-label={`Remove emoji ${emoji.id}`}
                    title="Remove"
                    onClick={() => {
                        removeEmoji(emoji.id);
                    }}
                    className="flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                    <Trash2 className="size-4" />
                </button>
            </div>
        </div>
    );
}

/** "Add by emoji ID": the field and its button; a refused id is explained under the label. */
function AddEmoji() {
    const [draft, setDraft] = useState('');
    const [refusal, setRefusal] = useState<string | null>(null);
    // Counts edits and adds: an answer is shown only while nothing came after its add.
    const latest = useRef(0);

    const add = () => {
        const sent = draft;
        if (sent.trim() === '') {
            return;
        }
        latest.current += 1;
        const request = latest.current;
        void addEmoji(sent).then((refused) => {
            if (latest.current !== request) {
                return;
            }
            setRefusal(refused === null ? null : sentence(refused));
            if (refused === null) {
                setDraft('');
            }
        });
    };

    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
            <div className="flex min-w-0 flex-1 flex-col gap-px">
                <span className="font-medium">Add by emoji ID</span>
                {refusal === null ? (
                    <span className="text-xs text-muted-foreground">
                        Paste the ID of any custom emoji from a sticker pack you
                        can use.
                    </span>
                ) : (
                    <span
                        role="alert"
                        className="text-xs text-error-subtle-foreground"
                    >
                        {refusal}
                    </span>
                )}
            </div>
            <input
                aria-label="Custom emoji ID"
                placeholder="5368324170671202286"
                inputMode="numeric"
                value={draft}
                onChange={(event) => {
                    latest.current += 1;
                    setDraft(event.target.value);
                    setRefusal(null);
                }}
                onKeyDown={(event) => {
                    if (event.key === 'Enter') {
                        add();
                    }
                }}
                className="h-9 w-[200px] min-w-0 rounded-md border border-input bg-card px-3 font-mono text-foreground outline-none focus-visible:border-primary-line"
            />
            <Button disabled={draft.trim() === ''} onClick={add}>
                <Plus />
                Add
            </Button>
        </div>
    );
}

/** `text` as a sentence: capitalized and closed with a period. */
function sentence(text: string): string {
    const capitalized = text.charAt(0).toUpperCase() + text.slice(1);
    return capitalized.endsWith('.') ? capitalized : `${capitalized}.`;
}
