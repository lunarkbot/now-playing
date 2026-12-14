import { ExternalLink, User } from 'lucide-react';
import { type ReactNode, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';

import {
    type BotProfile,
    botHandle,
    FAILURES,
    type TokenCheckError,
} from './bot.ts';
import {
    confirmOwner,
    openBot,
    type OwnerStatus,
    type Person,
    rejectOwner,
    useOwnerStatus,
} from './owner.ts';
import { WizardPage } from './WizardPage.tsx';

/** Step 2: the owner's `/start`, confirmed as the user's own. */
export function OwnerStep({
    bot,
    onBack,
    onDone,
}: {
    bot: BotProfile;
    onBack: () => void;
    onDone: () => void;
}) {
    const status = useOwnerStatus();
    // A failure of the user's own action, shown while the status it was made on stands: a
    // newer status, such as a new candidate or the owner bound, outdates it.
    const [failure, setFailure] = useState<{
        error: TokenCheckError;
        on: OwnerStatus | undefined;
    } | null>(null);
    const [binding, setBinding] = useState(false);
    const problem =
        failure !== null && failure.on === status
            ? failure.error
            : (status?.problem ?? null);
    const fail = (error: TokenCheckError | null) => {
        setFailure(error === null ? null : { error, on: status });
    };
    const owner = status?.owner ?? null;
    const candidate = status?.candidate ?? null;

    return (
        <WizardPage
            step={1}
            title="Confirm it's you"
            lead="The bot only listens to its owner. Anyone else who writes to it is ignored."
            canContinue={owner !== null}
            onContinue={onDone}
            // Once bound, the bot is set: another one needs the engine started over.
            onBack={owner === null ? onBack : undefined}
        >
            <div className="flex flex-col gap-4">
                <div className="flex items-center gap-3">
                    <Button
                        size="lg"
                        onClick={() => {
                            void openBot().then(fail);
                        }}
                    >
                        <ExternalLink />
                        Open {botHandle(bot)}
                    </Button>
                    <span className="text-xs text-muted-foreground">
                        then send <span className="font-mono">/start</span>
                    </span>
                </div>
                {owner !== null ? (
                    <PersonCard title="The bot listens to you." person={owner}>
                        <Pill tone="ok">Verified</Pill>
                    </PersonCard>
                ) : candidate !== null ? (
                    <PersonCard
                        title="Someone just sent /start. Is this you?"
                        person={candidate}
                    >
                        <div className="flex gap-2">
                            <Button
                                variant="primary"
                                disabled={binding}
                                onClick={() => {
                                    setBinding(true);
                                    void confirmOwner(candidate.id).then(
                                        (error) => {
                                            setBinding(false);
                                            fail(error);
                                        },
                                    );
                                }}
                            >
                                Yes, that's me
                            </Button>
                            <Button
                                disabled={binding}
                                onClick={() => {
                                    rejectOwner(candidate.id);
                                }}
                            >
                                Not me
                            </Button>
                        </div>
                    </PersonCard>
                ) : (
                    <div className="rounded-lg border border-border bg-card p-4 text-xs font-medium text-muted-foreground">
                        Waiting for /start…
                    </div>
                )}
                {problem !== null && (
                    <div>
                        <Pill tone="error">{FAILURES[problem]}</Pill>
                    </div>
                )}
            </div>
        </WizardPage>
    );
}

function PersonCard({
    title,
    person,
    children,
}: {
    title: string;
    person: Person;
    children: ReactNode;
}) {
    return (
        <div className="flex flex-col gap-3.5 rounded-lg border border-border bg-card p-4">
            <span className="text-xs font-medium text-muted-foreground">
                {title}
            </span>
            <div className="flex items-center gap-3">
                <span className="flex size-11 shrink-0 items-center justify-center rounded-full bg-secondary">
                    <User className="size-5" />
                </span>
                <div className="flex min-w-0 flex-col">
                    <span className="truncate text-sm font-semibold">
                        {person.name}
                    </span>
                    <span className="text-xs text-muted-foreground">
                        {person.username !== null && (
                            <>
                                <span className="font-mono">
                                    @{person.username}
                                </span>
                                {' · '}
                            </>
                        )}
                        ID <span className="tabular-nums">{person.id}</span>
                    </span>
                </div>
            </div>
            {children}
        </div>
    );
}
