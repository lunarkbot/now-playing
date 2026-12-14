import { Info, Plus } from 'lucide-react';

import { Button } from '@/components/ui/button.tsx';
import { SegmentedControl } from '@/components/ui/segmented-control.tsx';

import { EmojiGrid, EmojiPackView, PickAll } from './EmojiGrid.tsx';
import { Row, Section } from './layout.tsx';
import { EMOJI_INTERVALS, type EmojiMode, type Settings } from './settings.ts';
import { useEmojiAdder } from './useEmojiAdder.ts';
import { saveSettings } from './useSettings.ts';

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
                <div className="flex h-8 items-center justify-between">
                    <h2 className="text-[14px] font-semibold">Emoji set</h2>
                    {!fixed && settings.emojiSet.length > 0 && (
                        <PickAll settings={settings} />
                    )}
                </div>
                <div className="rounded-lg border border-border bg-card">
                    {settings.emojiSet.length > 0 && (
                        <div className="p-[18px]">
                            <EmojiGrid settings={settings} removable />
                        </div>
                    )}
                    <AddEmoji settings={settings} />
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

/**
 * "Add by ID or pack link": the field and its button, a refusal explained under the label,
 * and below them the pack a link opened.
 */
function AddEmoji({ settings }: { settings: Settings }) {
    const { draft, refusal, pack, busy, edit, add, closePack } =
        useEmojiAdder();
    return (
        <>
            <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
                <div className="flex min-w-0 flex-1 flex-col gap-px">
                    <span className="font-medium">Add by ID or pack link</span>
                    {refusal === null ? (
                        <span className="text-xs text-muted-foreground">
                            Paste a custom emoji ID or an emoji pack link, or
                            send custom emoji to your bot in Telegram.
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
                    aria-label="Custom emoji ID or pack link"
                    placeholder="Emoji ID or pack link"
                    value={draft}
                    onChange={(event) => {
                        edit(event.target.value);
                    }}
                    onKeyDown={(event) => {
                        if (event.key === 'Enter') {
                            add();
                        }
                    }}
                    className="h-9 w-[200px] min-w-0 rounded-md border border-input bg-card px-3 font-mono text-foreground outline-none focus-visible:border-primary-line"
                />
                <Button disabled={draft.trim() === '' || busy} onClick={add}>
                    <Plus />
                    Add
                </Button>
            </div>
            {pack !== null && (
                <div className="border-t border-border px-[18px] py-[14px]">
                    <EmojiPackView
                        pack={pack}
                        settings={settings}
                        onClose={closePack}
                    />
                </div>
            )}
        </>
    );
}
