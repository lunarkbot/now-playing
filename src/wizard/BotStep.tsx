import { Lock } from 'lucide-react';
import { type ReactNode, useEffect, useState } from 'react';

import { Pill } from '@/components/ui/pill.tsx';
import { cn } from '@/lib/utils.ts';

import {
    botHandle,
    checkToken,
    saveToken,
    storedBot,
    type TokenCheck,
    type TokenCheckError,
} from './bot.ts';
import { WizardPage } from './WizardPage.tsx';

/** How long typing has to pause before the token is checked with Telegram. */
const CHECK_AFTER_MS = 400;

/** How long a check that failed for a passing reason waits before it is made again. */
const RETRY_AFTER_MS = 10_000;

const FAILURES: Record<TokenCheckError, string> = {
    notAToken: 'Not a bot token',
    rejected: "Telegram doesn't know this token",
    offline: "Telegram can't be reached",
    refused: 'Telegram refused the check. Trying again shortly.',
    internal: 'Something went wrong',
};

/** What the step knows of the token: none typed, being checked, or checked. */
type Check =
    { readonly kind: 'empty' } | { readonly kind: 'checking' } | TokenCheck;

/** Whether `check` failed for a reason that may pass on its own. */
function passing(check: Check | null): boolean {
    return (
        check?.kind === 'failed' &&
        (check.error === 'offline' || check.error === 'refused')
    );
}

/** Step 1: the bot token, checked with Telegram as it is typed and stored on "Continue". */
export function BotStep({ onDone }: { onDone: () => void }) {
    const [token, setToken] = useState('');
    // The answer for a token, which stands only while that token is the one typed.
    const [answer, setAnswer] = useState<{
        token: string;
        check: TokenCheck;
    } | null>(null);
    // The bot of the token stored earlier, standing while nothing new is typed.
    const [stored, setStored] = useState<TokenCheck | null>(null);
    const [saving, setSaving] = useState(false);
    // Bumped to check again after a failure that may pass, such as no network.
    const [storedRetries, setStoredRetries] = useState(0);
    const [tokenRetries, setTokenRetries] = useState(0);

    useEffect(() => {
        let current = true;
        void storedBot().then((found) => {
            if (current) {
                setStored(found);
            }
        });
        return () => {
            current = false;
        };
    }, [storedRetries]);

    useEffect(() => {
        if (token.trim() === '') {
            return;
        }
        // An answer for a token typed over since would stand for the new one.
        let current = true;
        const timer = setTimeout(() => {
            void checkToken(token).then((check) => {
                if (current) {
                    setAnswer({ token, check });
                }
            });
        }, CHECK_AFTER_MS);
        return () => {
            current = false;
            clearTimeout(timer);
        };
    }, [token, tokenRetries]);

    const check: Check =
        token.trim() === ''
            ? { kind: 'empty' }
            : answer?.token === token
              ? answer.check
              : { kind: 'checking' };

    const typed = check.kind !== 'empty';
    const shown = typed ? check : stored;
    const found = shown?.kind === 'found';

    useEffect(() => {
        if (!passing(shown)) {
            return;
        }
        const timer = setTimeout(() => {
            if (typed) {
                setTokenRetries((count) => count + 1);
            } else {
                setStoredRetries((count) => count + 1);
            }
        }, RETRY_AFTER_MS);
        return () => {
            clearTimeout(timer);
        };
    }, [shown, typed]);

    const onContinue = () => {
        if (check.kind === 'empty') {
            onDone();
            return;
        }
        setSaving(true);
        void saveToken(token).then((result) => {
            setSaving(false);
            if (result.kind === 'found') {
                onDone();
            } else {
                setAnswer({ token, check: result });
            }
        });
    };

    return (
        <WizardPage
            step={0}
            title="Connect your bot"
            lead="Each person runs their own bot, so nothing is shared with anyone else."
            canContinue={found && !saving}
            onContinue={onContinue}
        >
            <div className="flex flex-col gap-4">
                <ol className="flex flex-col gap-2.5">
                    <Instruction number={1}>
                        Open <b className="font-semibold">@BotFather</b> in
                        Telegram and send{' '}
                        <span className="font-mono text-xs">/newbot</span>.
                    </Instruction>
                    <Instruction number={2}>
                        Pick a name and a username for the bot.
                    </Instruction>
                    <Instruction number={3}>
                        Copy the token it sends back and paste it here.
                    </Instruction>
                </ol>
                <div className="flex flex-col gap-2">
                    <label htmlFor="token" className="font-medium">
                        Bot token
                    </label>
                    <input
                        id="token"
                        type="password"
                        autoComplete="off"
                        spellCheck={false}
                        value={token}
                        disabled={saving}
                        placeholder={
                            stored?.kind === 'found'
                                ? 'Saved. Paste another token to replace it.'
                                : undefined
                        }
                        onChange={(event) => {
                            setToken(event.target.value);
                        }}
                        className={cn(
                            'h-9 min-w-0 rounded-md border bg-card px-3 font-mono disabled:opacity-45 text-xs text-foreground outline-none placeholder:font-sans placeholder:text-[13px] placeholder:text-muted-foreground',
                            check.kind === 'found'
                                ? 'border-primary-line'
                                : check.kind === 'failed'
                                  ? 'border-destructive'
                                  : 'border-input focus-visible:border-primary-line',
                        )}
                    />
                    <div className="flex min-h-[22px] items-center gap-2">
                        {shown?.kind === 'found' && (
                            <>
                                <Pill tone="ok">Bot found</Pill>
                                <span className="font-mono text-xs">
                                    {botHandle(shown.bot)}
                                </span>
                            </>
                        )}
                        {shown?.kind === 'failed' && (
                            <Pill tone="error">{FAILURES[shown.error]}</Pill>
                        )}
                        {shown?.kind === 'checking' && (
                            <Pill tone="neutral">Checking…</Pill>
                        )}
                    </div>
                </div>
                <p className="flex items-start gap-2 text-xs text-muted-foreground">
                    <Lock className="mt-px size-3.5 shrink-0" />
                    The token lives in Windows Credential Manager and goes only
                    to api.telegram.org.
                </p>
            </div>
        </WizardPage>
    );
}

function Instruction({
    number,
    children,
}: {
    number: number;
    children: ReactNode;
}) {
    return (
        <li className="flex items-start gap-3">
            <span className="flex size-[22px] shrink-0 items-center justify-center rounded-full bg-secondary text-[11.5px] font-semibold tabular-nums">
                {number}
            </span>
            <span className="leading-[22px]">{children}</span>
        </li>
    );
}
