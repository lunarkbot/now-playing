import { type ReactNode, useState } from 'react';

import { SegmentedControl } from '@/components/ui/segmented-control.tsx';
import { Switch } from '@/components/ui/switch.tsx';
import { cn } from '@/lib/utils.ts';

import {
    BIO_PREFIX_LIMIT,
    type EditCheck,
    type Settings,
    type Theme,
} from './settings.ts';
import { saveSettings } from './useSettings.ts';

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
    return (
        <div className="flex h-screen flex-col">
            <nav
                role="tablist"
                className="flex items-center gap-0.5 px-8 pt-1.5 pb-2"
            >
                <Tab active>General</Tab>
            </nav>
            <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto border-t border-border bg-layer px-8 pt-7 pb-8">
                <General settings={settings} />
            </main>
        </div>
    );
}

function Tab({ active, children }: { active: boolean; children: ReactNode }) {
    return (
        <button
            type="button"
            role="tab"
            aria-selected={active}
            className={
                active
                    ? "relative h-9 rounded-[6px] px-3 text-[13.5px] font-semibold text-foreground after:absolute after:bottom-[3px] after:left-1/2 after:h-[3px] after:w-4 after:-translate-x-1/2 after:rounded-full after:bg-primary-line after:content-['']"
                    : 'h-9 rounded-[6px] px-3 text-[13.5px] text-muted-foreground'
            }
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

function Section({ title, children }: { title: string; children: ReactNode }) {
    return (
        <section className="flex flex-col gap-2">
            <h2 className="text-[14px] font-semibold">{title}</h2>
            <div className="rounded-lg border border-border bg-card">
                {children}
            </div>
        </section>
    );
}

function Row({
    label,
    description,
    disabled = false,
    children,
}: {
    label: string;
    description: string;
    disabled?: boolean;
    children: ReactNode;
}) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
            <div className="flex min-w-0 flex-1 flex-col gap-px">
                <span
                    className={cn(
                        'font-medium',
                        disabled && 'text-muted-foreground',
                    )}
                >
                    {label}
                </span>
                <span className="text-xs text-muted-foreground">
                    {description}
                </span>
            </div>
            {children}
        </div>
    );
}
