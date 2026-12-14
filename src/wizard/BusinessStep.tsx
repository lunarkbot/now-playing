import { Check, RotateCw, X } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';
import { useSnapshot } from '@/flyout/useSnapshot.ts';

import {
    type BotProfile,
    botHandle,
    FAILURES,
    type TokenCheckError,
} from './bot.ts';
import { type BusinessCheck, checkBusiness } from './business.ts';
import { Instruction } from './Instruction.tsx';
import { WizardPage } from './WizardPage.tsx';

/** Step 3: the Business connection, checked again whenever the engine sees it change. */
export function BusinessStep({
    bot,
    onBack,
    onDone,
}: {
    bot: BotProfile;
    onBack: () => void;
    onDone: () => void;
}) {
    // The engine hears the owner connect the bot or change its rights, and its problem
    // changes with them: each change is a reason to ask Telegram again.
    const engineProblem = useSnapshot()?.problem ?? null;
    const [attempt, setAttempt] = useState(0);
    const reason = `${String(attempt)}:${engineProblem ?? ''}`;
    const [answer, setAnswer] = useState<{
        reason: string;
        result: BusinessCheck | TokenCheckError;
    } | null>(null);

    useEffect(() => {
        let current = true;
        void checkBusiness().then((result) => {
            if (current) {
                setAnswer({ reason, result });
            }
        });
        return () => {
            current = false;
        };
    }, [reason]);

    const checking = answer?.reason !== reason;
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
                </div>
                <div className="flex items-center gap-3">
                    <Button
                        disabled={checking}
                        onClick={() => {
                            setAttempt((count) => count + 1);
                        }}
                    >
                        <RotateCw />
                        Check again
                    </Button>
                    {failure !== null && !checking && (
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
