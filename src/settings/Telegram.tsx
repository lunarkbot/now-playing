import { ExternalLink, RotateCw, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { Pill } from '@/components/ui/pill.tsx';
import {
    botHandle,
    FAILURES,
    storedBot,
    type TokenCheck,
    type TokenCheckError,
} from '@/wizard/bot.ts';
import { type BusinessCheck, checkBusiness } from '@/wizard/business.ts';
import { requestEmojiAccess, useEmojiGrant } from '@/wizard/emoji.ts';
import type { Person } from '@/wizard/owner.ts';

import { Row, Section } from './layout.tsx';
import { boundOwner, forgetToken, openSetup } from './telegram.ts';

/** What one "Check connection" found. */
interface Found {
    readonly attempt: number;
    readonly bot: TokenCheck | null;
    readonly owner: Person | null | TokenCheckError;
    readonly business: BusinessCheck | TokenCheckError;
}

/** What a row says when its check failed: the tab checks again only when asked. */
const ROW_FAILURES: Record<
    TokenCheckError,
    [description: string, pill: string]
> = {
    notAToken: ['No bot set up yet.', 'Not set up'],
    rejected: [
        "Telegram doesn't know this token. Replace it with the bot's current one.",
        'Rejected',
    ],
    offline: [
        "Telegram can't be reached. Check the connection again once you're online.",
        'Offline',
    ],
    refused: [
        'Telegram refused the check. Check the connection again in a minute.',
        'Refused',
    ],
    internal: [
        'Something went wrong. Check the connection to try again.',
        'Error',
    ],
};

/** Why "Forget token" kept the token. */
const FORGET_FAILURES: Record<TokenCheckError, string> = {
    notAToken: "The token couldn't be forgotten, so it is kept. Try again.",
    rejected: "The token couldn't be forgotten, so it is kept. Try again.",
    offline:
        "Telegram can't be reached to put your bio and emoji status back, so the token is kept. Try again once you're online.",
    refused:
        "Telegram didn't take your bio and emoji status back yet, so the token is kept. Try again in a minute.",
    internal: "The token couldn't be forgotten, so it is kept. Try again.",
};

/** The Telegram tab: the bot, its owner and token, and what Telegram lets the bot do. */
export function Telegram() {
    const [attempt, setAttempt] = useState(0);
    // Whether the next check is the user's "Check connection".
    const clicked = useRef(false);
    const [found, setFound] = useState<Found | null>(null);
    const { granted } = useEmojiGrant();
    const [busy, setBusy] = useState(false);
    const [failure, setFailure] = useState<string | null>(null);
    // "Forget token" asks once more: undoing it means the whole setup again.
    const [confirming, setConfirming] = useState(false);

    useEffect(() => {
        let current = true;
        const retry = clicked.current;
        clicked.current = false;
        void Promise.all([
            storedBot(),
            boundOwner(),
            checkBusiness(retry),
        ]).then(([bot, owner, business]) => {
            if (current) {
                setFound({ attempt, bot, owner, business });
            }
        });
        return () => {
            current = false;
        };
    }, [attempt]);

    // The wizard, opened from here, changes the bot and the owner in a window of its own.
    useEffect(() => {
        const refresh = () => {
            setAttempt((count) => count + 1);
        };
        window.addEventListener('focus', refresh);
        return () => {
            window.removeEventListener('focus', refresh);
        };
    }, []);

    const checking = found?.attempt !== attempt;
    const stored = found !== null && found.bot !== null;
    // A grant heard before the token was forgotten belongs to that bot.
    const grantShown = stored && granted === true;
    const owner = found?.owner;
    // The Mini App's button goes to the owner: none bound, there is no one to send it to.
    const bound =
        owner !== undefined && owner !== null && typeof owner !== 'string';

    const forget = () => {
        setBusy(true);
        setFailure(null);
        void forgetToken().then((error) => {
            setBusy(false);
            setConfirming(false);
            if (error === null) {
                setAttempt((count) => count + 1);
            } else {
                setFailure(FORGET_FAILURES[error]);
            }
        });
    };

    const request = () => {
        setBusy(true);
        setFailure(null);
        void requestEmojiAccess().then((error) => {
            setBusy(false);
            if (error !== null) {
                setFailure(
                    error === 'refused'
                        ? "Telegram didn't take the bot's message. Check that you haven't blocked the bot, then try again."
                        : FAILURES[error],
                );
            }
        });
    };

    return (
        <>
            <h1 className="text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
                Telegram
            </h1>
            <Section title="Bot">
                <BotRow bot={found?.bot} />
                <OwnerRow owner={found?.owner} />
                <Row
                    label="Bot token"
                    description={
                        found !== null && !stored
                            ? 'None stored. Set up the app to add one.'
                            : confirming
                              ? 'Forget the token and your owner binding? Your bio and emoji status are put back first; using the app again means setting it up again.'
                              : 'Stored in Windows Credential Manager, not in a file.'
                    }
                >
                    {found !== null && !stored ? (
                        <Button variant="primary" onClick={openSetup}>
                            Set up
                        </Button>
                    ) : confirming ? (
                        <div className="flex gap-2">
                            <Button
                                disabled={busy}
                                onClick={() => {
                                    setConfirming(false);
                                }}
                            >
                                Cancel
                            </Button>
                            <Button
                                variant="danger"
                                disabled={busy}
                                onClick={forget}
                            >
                                <Trash2 />
                                Forget
                            </Button>
                        </div>
                    ) : (
                        <div className="flex gap-2">
                            <Button disabled={busy} onClick={openSetup}>
                                Replace
                            </Button>
                            <Button
                                variant="danger"
                                disabled={busy || found === null}
                                onClick={() => {
                                    setConfirming(true);
                                }}
                            >
                                <Trash2 />
                                Forget token
                            </Button>
                        </div>
                    )}
                </Row>
            </Section>
            <Section title="Permissions">
                <BusinessRow business={found?.business} />
                <Row
                    label="Emoji status access"
                    description={
                        grantShown
                            ? 'Granted once in Telegram through the Mini App.'
                            : 'Open Mini App sends you a button in Telegram. Tap it, then Allow: the app sees it on its own.'
                    }
                >
                    <div className="flex items-center gap-2">
                        <Pill tone={grantShown ? 'ok' : 'neutral'}>
                            {grantShown ? 'Granted' : 'Not granted'}
                        </Pill>
                        <Button disabled={busy || !bound} onClick={request}>
                            <ExternalLink />
                            Open Mini App
                        </Button>
                    </div>
                </Row>
            </Section>
            <div className="flex items-center gap-3">
                <Button
                    disabled={checking}
                    onClick={() => {
                        clicked.current = true;
                        setAttempt((count) => count + 1);
                    }}
                >
                    <RotateCw />
                    Check connection
                </Button>
                {failure !== null && <Pill tone="error">{failure}</Pill>}
            </div>
        </>
    );
}

function BotRow({ bot }: { bot: TokenCheck | null | undefined }) {
    if (bot === undefined) {
        return (
            <Row label="Bot" description="Checking…">
                {null}
            </Row>
        );
    }
    if (bot === null) {
        return (
            <Row label="Bot" description="No bot set up yet.">
                <Pill tone="neutral">Not set up</Pill>
            </Row>
        );
    }
    if (bot.kind === 'failed') {
        return <FailedRow label="Bot" error={bot.error} />;
    }
    return (
        <Row
            label="Bot"
            description={
                <span className="font-mono">{botHandle(bot.bot)}</span>
            }
        >
            <Pill tone="ok">Connected</Pill>
        </Row>
    );
}

function OwnerRow({
    owner,
}: {
    owner: Person | null | TokenCheckError | undefined;
}) {
    if (owner === undefined) {
        return (
            <Row label="Owner" description="Checking…">
                {null}
            </Row>
        );
    }
    if (typeof owner === 'string') {
        return <FailedRow label="Owner" error={owner} />;
    }
    if (owner === null) {
        return (
            <Row label="Owner" description="Nobody yet: finish the setup.">
                <Pill tone="neutral">Not set</Pill>
            </Row>
        );
    }
    return (
        <Row
            label="Owner"
            description={`${owner.name}. Messages from anyone else are ignored.`}
        >
            <Pill tone="ok">Verified</Pill>
        </Row>
    );
}

function BusinessRow({
    business,
}: {
    business: BusinessCheck | TokenCheckError | undefined;
}) {
    if (business === undefined) {
        return (
            <Row label="Business connection" description="Checking…">
                {null}
            </Row>
        );
    }
    if (typeof business === 'string') {
        return <FailedRow label="Business connection" error={business} />;
    }
    const [description, pill] = businessState(business);
    return (
        <Row label="Business connection" description={description}>
            <Pill tone={business.ready ? 'ok' : 'error'}>{pill}</Pill>
        </Row>
    );
}

/** A row whose check failed; with no token stored that is no error, only setup not done. */
function FailedRow({
    label,
    error,
}: {
    label: string;
    error: TokenCheckError;
}) {
    const [description, pill] = ROW_FAILURES[error];
    return (
        <Row label={label} description={description}>
            <Pill tone={error === 'notAToken' ? 'neutral' : 'error'}>
                {pill}
            </Pill>
        </Row>
    );
}

/** What the Business row says of `check`, and its pill. */
function businessState(check: BusinessCheck): [string, string] {
    if (!check.active) {
        return [
            'Not connected. Telegram → Settings → Business → Chatbots, then add the bot.',
            'Not active',
        ];
    }
    if (!check.canEditBio) {
        return [
            'The bot may not edit your bio: allow Edit bio.',
            'No bio right',
        ];
    }
    if (check.reachesChats) {
        return [
            'The bot has access to your chats: turn Manage Messages off, all but Read Messages.',
            'Too many rights',
        ];
    }
    if (check.movesStarsOrGifts) {
        return [
            'The bot may move your Stars or gifts: turn those rights off.',
            'Too many rights',
        ];
    }
    return ['Edit bio only. The bot has no access to your chats.', 'Active'];
}
