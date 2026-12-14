import { Plus } from 'lucide-react';

import { Button } from '@/components/ui/button.tsx';
import { EmojiGrid, EmojiPackView, PickAll } from '@/settings/EmojiGrid.tsx';
import { isChosen, type Settings } from '@/settings/settings.ts';
import { useEmojiAdder } from '@/settings/useEmojiAdder.ts';
import { useSettings } from '@/settings/useSettings.ts';

import { WizardPage } from './WizardPage.tsx';

/** How the step introduces the set: the mode in force, which a wizard opened again may not
 * have at its default. */
function lead(settings: Settings | undefined): string {
    const mode = 'You can change the mode in Settings.';
    switch (settings?.emojiMode) {
        case 'fixed':
            return `The one you choose is set every time music plays. ${mode}`;
        case 'everyN':
            return `Every ${String(settings.emojiInterval)} minutes while music plays, one of them is picked at random. ${mode}`;
        case 'eachSession':
        case undefined:
            return `Each session, one of them is picked at random when music starts. ${mode}`;
    }
}

/** Step 5: the emoji set as tiles; in the fixed mode, the one emoji. */
export function EmojiSetStep({
    onBack,
    onDone,
}: {
    onBack: () => void;
    onDone: () => void;
}) {
    const settings = useSettings();
    const set = settings?.emojiSet ?? [];
    const selected =
        settings === undefined
            ? 0
            : set.filter((emoji) => isChosen(settings, emoji.id, emoji.picked))
                  .length;

    return (
        <WizardPage
            step={4}
            title="Choose your emoji"
            lead={lead(settings)}
            canContinue={settings !== undefined}
            onContinue={onDone}
            continueLabel="Start broadcasting"
            onBack={onBack}
        >
            <div className="flex flex-col gap-4">
                {settings === undefined || set.length === 0 ? (
                    <p className="text-muted-foreground">
                        No emoji yet. Send custom emoji to your bot in Telegram,
                        or add them below.
                    </p>
                ) : (
                    <>
                        <EmojiGrid settings={settings} removable={false} />
                        <div className="flex h-8 items-center justify-between">
                            <span className="text-xs text-muted-foreground tabular-nums">
                                {selected} selected
                            </span>
                            {settings.emojiMode !== 'fixed' && (
                                <PickAll settings={settings} />
                            )}
                        </div>
                    </>
                )}
                <AddEmoji settings={settings} />
            </div>
        </WizardPage>
    );
}

/**
 * "Add by ID or pack link": the field above its button's row, a refusal explained below, and
 * under them the pack a link opened.
 */
function AddEmoji({ settings }: { settings: Settings | undefined }) {
    const { draft, refusal, pack, busy, edit, add, closePack } =
        useEmojiAdder();
    return (
        <div className="flex flex-col gap-1.5">
            <div className="flex items-end gap-2">
                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <label htmlFor="emoji-id" className="font-medium">
                        Add by ID or pack link
                    </label>
                    <input
                        id="emoji-id"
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
                        className="h-9 min-w-0 rounded-[7px] border border-input bg-card px-3 font-mono text-xs text-foreground outline-none focus-visible:border-primary-line"
                    />
                </div>
                <Button
                    className="h-9"
                    disabled={draft.trim() === '' || busy}
                    onClick={add}
                >
                    <Plus />
                    Add
                </Button>
            </div>
            {refusal !== null && (
                <span
                    role="alert"
                    className="text-xs text-error-subtle-foreground"
                >
                    {refusal}
                </span>
            )}
            {pack !== null && settings !== undefined && (
                <div className="mt-2">
                    <EmojiPackView
                        pack={pack}
                        settings={settings}
                        onClose={closePack}
                    />
                </div>
            )}
        </div>
    );
}
