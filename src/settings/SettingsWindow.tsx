import { type ReactNode, useEffect, useRef, useState } from 'react';

import { SegmentedControl } from '@/components/ui/segmented-control.tsx';
import { Switch } from '@/components/ui/switch.tsx';
import { useWindowFocused } from '@/lib/useWindowFocused.ts';
import { cn } from '@/lib/utils.ts';

import { About } from './About.tsx';
import { type Autostart, readAutostart, setAutostart } from './autostart.ts';
import { EmojiStatus } from './EmojiStatus.tsx';
import { Row, Section } from './layout.tsx';

import {
    BIO_PREFIX_LIMIT,
    type EditCheck,
    type Settings,
    type Theme,
} from './settings.ts';
import { Sources } from './Sources.tsx';
import { Telegram } from './Telegram.tsx';
import { saveSettings } from './useSettings.ts';

type Page = 'general' | 'sources' | 'telegram' | 'emoji' | 'about';

const PAGES: readonly { page: Page; label: string }[] = [
    { page: 'general', label: 'General' },
    { page: 'sources', label: 'Sources' },
    { page: 'telegram', label: 'Telegram' },
    { page: 'emoji', label: 'Emoji status' },
];

const THEMES: readonly { value: Theme; label: string }[] = [
    { value: 'system', label: 'System' },
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
];

const EDIT_CHECKS: readonly { value: EditCheck; label: string }[] = [
    { value: 'trackChange', label: 'Each track' },
    { value: 'every30s', label: '30 s' },
    { value: 'every60s', label: '60 s' },
];

/** The Settings window: top tabs over the content, which scrolls when taller than the window. */
export function SettingsWindow({ settings }: { settings: Settings }) {
    const [page, setPage] = useState<Page>('general');
    return (
        <div className="flex h-screen flex-col">
            <nav
                role="tablist"
                className="flex items-center gap-0.5 px-8 pt-1.5 pb-2"
            >
                {PAGES.map((tab) => (
                    <Tab
                        key={tab.page}
                        active={tab.page === page}
                        onSelect={() => {
                            setPage(tab.page);
                        }}
                    >
                        {tab.label}
                    </Tab>
                ))}
                {/* Apart from the settings: it holds no setting. */}
                <Tab
                    className="ml-auto"
                    active={page === 'about'}
                    onSelect={() => {
                        setPage('about');
                    }}
                >
                    About
                </Tab>
            </nav>
            <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto border-t border-border bg-layer px-8 pt-7 pb-8">
                {page === 'general' && <General settings={settings} />}
                {page === 'sources' && <Sources settings={settings} />}
                {page === 'telegram' && <Telegram />}
                {page === 'emoji' && <EmojiStatus settings={settings} />}
                {page === 'about' && <About />}
            </main>
        </div>
    );
}

function Tab({
    active,
    onSelect,
    className,
    children,
}: {
    active: boolean;
    onSelect: () => void;
    className?: string;
    children: ReactNode;
}) {
    return (
        <button
            type="button"
            role="tab"
            aria-selected={active}
            onClick={onSelect}
            className={cn(
                active
                    ? "relative h-9 rounded-[6px] px-3 text-[13.5px] font-semibold text-foreground after:absolute after:bottom-[3px] after:left-1/2 after:h-[3px] after:w-4 after:-translate-x-1/2 after:rounded-full after:bg-primary-line after:content-['']"
                    : 'h-9 rounded-[6px] px-3 text-[13.5px] text-muted-foreground',
                className,
            )}
        >
            {children}
        </button>
    );
}

function General({ settings }: { settings: Settings }) {
    return (
        <>
            <h1 className="text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
                General
            </h1>
            <Section title="Appearance">
                <Row
                    label="Theme"
                    description="Follows Windows unless you pick one."
                >
                    <SegmentedControl
                        label="Theme"
                        value={settings.theme}
                        options={THEMES}
                        onValueChange={(theme) => {
                            void saveSettings({ theme });
                        }}
                    />
                </Row>
            </Section>
            <Section title="Startup">
                <StartWithWindows />
            </Section>
            <Section title="Behavior">
                <Row
                    label="Restore my bio on quit or sleep"
                    description="Puts your original bio and emoji status back before the PC sleeps or the app closes."
                >
                    <Switch
                        label="Restore my bio"
                        checked={settings.restoreOnQuitOrSleep}
                        onCheckedChange={(restoreOnQuitOrSleep) => {
                            void saveSettings({ restoreOnQuitOrSleep });
                        }}
                    />
                </Row>
                <Row
                    label="Leave my manual edits alone"
                    description="If you change your bio or status yourself while music plays, Now Playing Status stays out of the way."
                >
                    <Switch
                        label="Leave manual edits alone"
                        checked={settings.leaveManualEdits}
                        onCheckedChange={(leaveManualEdits) => {
                            void saveSettings({ leaveManualEdits });
                        }}
                    />
                </Row>
                <Row
                    label="Look for manual edits"
                    description="Reads your bio between tracks too, so an edit pauses broadcasting sooner."
                    disabled={!settings.leaveManualEdits}
                >
                    <SegmentedControl
                        label="Look for manual edits"
                        value={settings.editCheck}
                        options={EDIT_CHECKS}
                        disabled={!settings.leaveManualEdits}
                        onValueChange={(editCheck) => {
                            void saveSettings({ editCheck });
                        }}
                    />
                </Row>
            </Section>
            <Section title="Bio">
                <Row
                    label="Bio prefix"
                    description="Shown before Artist — Title."
                >
                    <BioPrefixInput prefix={settings.bioPrefix} />
                </Row>
            </Section>
        </>
    );
}

/** What "Start with Windows" says in each state Windows reports. */
const AUTOSTART_DESCRIPTIONS: Record<Autostart, string> = {
    unavailable: 'Available when installed from the Microsoft Store.',
    off: 'Opens quietly in the tray after you sign in.',
    on: 'Opens quietly in the tray after you sign in.',
    offByUser:
        'Turned off in Windows. Turn it on in Settings › Apps › Startup.',
    offByPolicy: 'Turned off by your organization.',
    onByPolicy: 'Turned on by your organization.',
};

/**
 * The switch for the package's startup task, as Windows keeps it: read again each time the
 * window comes back, since Task Manager and Windows Settings change it too.
 */
function StartWithWindows() {
    const focused = useWindowFocused();
    const [state, setState] = useState<Autostart | Error | null>(null);
    const [busy, setBusy] = useState(false);
    // Only the latest request's answer is shown: a read sent before a change can land after it.
    const latest = useRef(0);
    // No read is sent while a change is on its way: it could answer with the state before it.
    const changing = useRef(false);

    const ask = (request: Promise<Autostart | Error>, change: boolean) => {
        const id = ++latest.current;
        changing.current = change;
        setBusy(change);
        void request.then((answer) => {
            if (id === latest.current) {
                changing.current = false;
                setState(answer);
                setBusy(false);
            }
        });
    };

    // On mount too, whatever the focus: the window may open without it, or get it before the
    // focus listener is in place.
    useEffect(() => {
        if (!changing.current) {
            ask(readAutostart(), false);
        }
    }, [focused]);

    const changeable = state === 'on' || state === 'off';
    return (
        <Row
            label="Start with Windows"
            description={
                state instanceof Error
                    ? 'Windows did not say whether it starts the app. Come back to this window to ask again.'
                    : AUTOSTART_DESCRIPTIONS[state ?? 'off']
            }
            disabled={!changeable}
        >
            <Switch
                label="Start with Windows"
                checked={state === 'on' || state === 'onByPolicy'}
                disabled={!changeable || busy}
                onCheckedChange={(on) => {
                    ask(setAutostart(on), true);
                }}
            />
        </Row>
    );
}

/**
 * Edits the prefix as typed, and saves it when the field is left or Enter is pressed; the
 * field then shows the prefix as kept, trimmed or, if refused, as it was.
 */
function BioPrefixInput({ prefix }: { prefix: string }) {
    const [draft, setDraft] = useState(prefix);

    const commit = () => {
        if (draft.trim() === prefix) {
            setDraft(prefix);
            return;
        }
        const sent = draft;
        void saveSettings({ bioPrefix: sent }).then((kept) => {
            // Typing that went on while the save was out wins over its answer.
            setDraft((current) =>
                current === sent ? (kept?.bioPrefix ?? prefix) : current,
            );
        });
    };

    return (
        <input
            aria-label="Bio prefix"
            value={draft}
            maxLength={BIO_PREFIX_LIMIT}
            onChange={(event) => {
                setDraft(event.target.value);
            }}
            onBlur={commit}
            onKeyDown={(event) => {
                if (event.key === 'Enter') {
                    commit();
                }
            }}
            className="h-9 w-24 min-w-0 rounded-md border border-input bg-card px-3 text-foreground outline-none focus-visible:border-primary-line"
        />
    );
}
