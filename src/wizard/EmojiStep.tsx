import { ExternalLink } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';

import { FAILURES, type TokenCheckError } from './bot.ts';
import { emojiAccessGranted, requestEmojiAccess } from './emoji.ts';
import { WizardPage } from './WizardPage.tsx';

/** How often the step asks whether the engine has heard the owner's grant. */
const GRANT_POLL_MS = 2_000;

/** What a failed "Open Mini App" says: it is sent once, never again on its own. */
const REQUEST_FAILURES: Record<TokenCheckError, string> = {
    ...FAILURES,
    refused:
        "Telegram didn't take the bot's message. Check that you haven't blocked the bot, then try again.",
};

/** Step 4: emoji status access, seen by the app on its own once the owner allows it. */
export function EmojiStep({
    onBack,
    onDone,
    onSkip,
}: {
    onBack: () => void;
    onDone: () => void;
    /** Finishes setup without the emoji status: the bio alone. */
    onSkip: () => void;
}) {
    const { granted, problem } = useGrant();
    const [sending, setSending] = useState(false);
    const [failure, setFailure] = useState<TokenCheckError | null>(null);

    const request = () => {
        setSending(true);
        setFailure(null);
        void requestEmojiAccess().then((error) => {
            setSending(false);
            setFailure(error);
        });
    };

    return (
        <WizardPage
            step={3}
            title="Allow emoji status"
            lead="Telegram asks once whether the bot may change your emoji status. Skip this if you only want the bio."
            canContinue={granted === true}
            onContinue={onDone}
            onBack={onBack}
        >
            <div className="flex flex-col gap-4">
                <div className="rounded-lg border border-border bg-card">
                    <StepRow
                        number={1}
                        label="Open the Mini App"
                        description="The bot sends you a button in Telegram. Tap it, then Allow."
                    >
                        <Button
                            variant="primary"
                            disabled={sending}
                            onClick={request}
                        >
                            <ExternalLink />
                            Open Mini App
                        </Button>
                    </StepRow>
                    <StepRow
                        number={2}
                        label="Your answer"
                        description="The app sees it on its own once you allow."
                    >
                        <Pill tone={granted === true ? 'ok' : 'neutral'}>
                            {granted === true ? 'Granted' : 'Waiting…'}
                        </Pill>
                    </StepRow>
                </div>
                {granted !== true && (failure !== null || problem !== null) && (
                    <div>
                        <Pill tone="error">
                            {failure !== null
                                ? REQUEST_FAILURES[failure]
                                : problem !== null && FAILURES[problem]}
                        </Pill>
                    </div>
                )}
                <div>
                    <Button
                        variant="ghost"
                        className="-ml-3.5 underline underline-offset-3"
                        onClick={onSkip}
                    >
                        Skip, bio only
                    </Button>
                </div>
            </div>
        </WizardPage>
    );
}

/** The grant as last known (`null` until first answered), and why it cannot be heard. */
function useGrant(): {
    granted: boolean | null;
    problem: TokenCheckError | null;
} {
    const [granted, setGranted] = useState<boolean | null>(null);
    const [problem, setProblem] = useState<TokenCheckError | null>(null);
    useEffect(() => {
        let live = true;
        let timer: ReturnType<typeof setTimeout> | undefined;
        const ask = () => {
            void emojiAccessGranted().then((answer) => {
                if (!live) {
                    return;
                }
                if (typeof answer === 'boolean') {
                    setGranted(answer);
                    setProblem(null);
                } else {
                    setProblem(answer);
                }
                timer = setTimeout(ask, GRANT_POLL_MS);
            });
        };
        ask();
        return () => {
            live = false;
            clearTimeout(timer);
        };
    }, []);
    return { granted, problem };
}

function StepRow({
    number,
    label,
    description,
    children,
}: {
    number: number;
    label: string;
    description: string;
    children: ReactNode;
}) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
            <span className="flex size-[22px] shrink-0 items-center justify-center rounded-full bg-secondary text-[11.5px] font-semibold tabular-nums">
                {number}
            </span>
            <div className="flex min-w-0 flex-1 flex-col gap-px">
                <span className="font-medium">{label}</span>
                <span className="text-xs text-muted-foreground">
                    {description}
                </span>
            </div>
            {children}
        </div>
    );
}
