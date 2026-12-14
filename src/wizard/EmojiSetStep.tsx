import { Plus, Smile } from 'lucide-react';
import { useRef, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Switch } from '@/components/ui/switch.tsx';
import { sentence } from '@/lib/sentence.ts';
import {
    addEmoji,
    setEmojiPicked,
    useSettings,
} from '@/settings/useSettings.ts';

import { WizardPage } from './WizardPage.tsx';

/** Step 5: the emoji set the random modes pick from, as plain ids until tiles exist. */
export function EmojiSetStep({
    onBack,
    onDone,
}: {
    onBack: () => void;
    onDone: () => void;
}) {
    const settings = useSettings();
    const set = settings?.emojiSet ?? [];
    const picked = set.filter((emoji) => emoji.picked).length;

    return (
        <WizardPage
            step={4}
            title="Choose your emoji"
            lead="Each session, one of them is picked at random when music starts. You can change the mode in Settings."
            canContinue={settings !== undefined}
            onContinue={onDone}
            continueLabel="Start broadcasting"
            onBack={onBack}
        >
            <div className="flex flex-col gap-4">
                {set.length === 0 ? (
                    <p className="text-muted-foreground">
                        No emoji yet. Add one by its ID below.
                    </p>
                ) : (
                    <>
                        <div className="rounded-lg border border-border bg-card">
                            {set.map((emoji) => (
                                <div
                                    key={emoji.id}
                                    className="flex items-center gap-4 border-t border-border px-[18px] py-2.5 first:border-t-0"
                                >
                                    <span className="flex size-8 shrink-0 items-center justify-center rounded-[8px] bg-secondary text-primary-subtle-foreground">
                                        <Smile className="size-4" />
                                    </span>
                                    <span className="min-w-0 flex-1 truncate font-mono text-[13px]">
                                        {emoji.id}
                                    </span>
                                    <Switch
                                        label={`Pick emoji ${emoji.id}`}
                                        checked={emoji.picked}
                                        onCheckedChange={(on) => {
                                            setEmojiPicked(emoji.id, on);
                                        }}
                                    />
                                </div>
                            ))}
                        </div>
                        <span className="text-xs text-muted-foreground tabular-nums">
                            {picked} selected
                        </span>
                    </>
                )}
                <AddEmoji />
            </div>
        </WizardPage>
    );
}

/** "Add by emoji ID": the field above its button's row; a refused id is explained below. */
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
        <div className="flex flex-col gap-1.5">
            <div className="flex items-end gap-2">
                <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <label htmlFor="emoji-id" className="font-medium">
                        Add by emoji ID
                    </label>
                    <input
                        id="emoji-id"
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
                        className="h-9 min-w-0 rounded-[7px] border border-input bg-card px-3 font-mono text-xs text-foreground outline-none focus-visible:border-primary-line"
                    />
                </div>
                <Button
                    className="h-9"
                    disabled={draft.trim() === ''}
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
        </div>
    );
}
