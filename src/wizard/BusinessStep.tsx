import { Check, RotateCw, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';

import {
    type BotProfile,
    botHandle,
    FAILURES,
    type TokenCheckError,
} from './bot.ts';
import { type BusinessCheck, checkBusiness } from './business.ts';
import { Instruction } from './Instruction.tsx';
import { WizardPage } from './WizardPage.tsx';

/** How long the step waits after each answer before asking Telegram again. */
const RECHECK_AFTER_MS = 5_000;

/** Step 3: the Business connection, checked again every few seconds while shown. */
export function BusinessStep({
    bot,
    onBack,
    onDone,
}: {
    bot: BotProfile;
    onBack: () => void;
    onDone: () => void;
}) {
    // Asked again on a timer: a change of chat access alone changes nothing the engine
    // publishes, and Telegram sends no update for a failure to pass.
    const [attempt, setAttempt] = useState(0);
    // Whether the next check is the user's "Check again" rather than the timer's.
    const clicked = useRef(false);
    const [answer, setAnswer] = useState<{
        attempt: number;
        result: BusinessCheck | TokenCheckError;
    } | null>(null);

    useEffect(() => {
        let current = true;
        const retry = clicked.current;
        clicked.current = false;
        void checkBusiness(retry).then((result) => {
            if (current) {
                setAnswer({ attempt, result });
            }
        });
        return () => {
            current = false;
        };
    }, [attempt]);

    const answered = answer?.attempt;
    useEffect(() => {
        if (answered === undefined) {
            return;
        }
        const timer = setTimeout(() => {
            // "Check again" may have started a newer check meanwhile.
            setAttempt((count) => (count === answered ? count + 1 : count));
        }, RECHECK_AFTER_MS);
        return () => {
            clearTimeout(timer);
        };
    }, [answered]);

    // Only the first answer is waited for: later checks keep the last one shown.
    const checking = answer === null;
    const result = answer?.result;
    const check = typeof result === 'object' ? result : null;
    const failure = typeof result === 'string' ? result : null;

    return (
        <WizardPage
            step={2}
            title="Add the Business connection"
            lead="Telegram Premium is needed. The bot gets one right only: editing your bio."
            canContinue={check?.ready === true}
            onContinue={onDone}
            onBack={onBack}
        >
            <div className="flex flex-col gap-4">
                <ol className="flex flex-col gap-2.5">
                    <Instruction number={1}>
                        Telegram →{' '}
                        <b className="font-semibold">
                            Settings → Business → Chatbots
                        </b>
                        .
                    </Instruction>
                    <Instruction number={2}>
                        Add{' '}
                        <span className="font-mono text-xs">
                            {botHandle(bot)}
                        </span>
                        .
                    </Instruction>
                    <Instruction number={3}>
                        For chats, choose{' '}
                        <b className="font-semibold">Only Selected Chats</b> and
                        pick only the chat with the bot.
                    </Instruction>
                    <Instruction number={4}>
                        Allow <b className="font-semibold">Edit bio</b> and
                        nothing else.
                    </Instruction>
                    <Instruction number={5}>
                        <b className="font-semibold">Manage Messages</b> (all
                        but Read Messages, which stays on),{' '}
                        <b className="font-semibold">Transfer Stars</b>,{' '}
                        <b className="font-semibold">
                            Transfer and Upgrade Gifts
                        </b>{' '}
                        and{' '}
                        <b className="font-semibold">Convert Gifts to Stars</b>{' '}
                        must be off: the wizard checks them and won't continue
                        until they are.
                    </Instruction>
                </ol>
                <div className="rounded-lg border border-border bg-card">
                    <Row
                        label="Connection is active"
                        passes={check?.active}
                        yes="Yes"
                        no="No"
                        checking={checking}
                    />
                    <Row
                        label="Can edit bio"
                        passes={check?.canEditBio}
                        yes="Yes"
                        no="No"
                        checking={checking}
                    />
                    <Row
                        label="Access to chats"
                        passes={
                            check === null ? undefined : !check.reachesChats
                        }
                        yes="None"
                        no="Allowed"
                        checking={checking}
                    />
                    <Row
                        label="Transfer of Stars and gifts"
                        passes={
                            check === null
                                ? undefined
                                : !check.movesStarsOrGifts
                        }
                        yes="None"
                        no="Allowed"
                        checking={checking}
                    />
                </div>
                <div className="flex items-center gap-3">
                    <Button
                        onClick={() => {
                            clicked.current = true;
                            setAttempt((count) => count + 1);
                        }}
                    >
                        <RotateCw />
                        Check again
                    </Button>
                    {failure !== null && (
                        <Pill tone="error">{FAILURES[failure]}</Pill>
                    )}
                </div>
            </div>
        </WizardPage>
    );
}

function Row({
    label,
    passes,
    yes,
    no,
    checking,
}: {
    label: string;
    /** `undefined` while not known. */
    passes: boolean | undefined;
    yes: string;
    no: string;
    checking: boolean;
}) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-4 py-2.5 first:border-t-0">
            {passes === false ? (
                <X className="size-4 shrink-0" />
            ) : (
                <Check
                    className={
                        passes === true
                            ? 'size-4 shrink-0'
                            : 'size-4 shrink-0 opacity-0'
                    }
                />
            )}
            <span className="min-w-0 flex-1 font-medium">{label}</span>
            {passes === undefined ? (
                <Pill tone="neutral">{checking ? 'Checking…' : 'Unknown'}</Pill>
            ) : (
                <Pill tone={passes ? 'ok' : 'error'}>{passes ? yes : no}</Pill>
            )}
        </div>
    );
}
