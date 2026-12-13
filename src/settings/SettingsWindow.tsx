import { type ReactNode, useState } from 'react';

import { SegmentedControl } from '@/components/ui/segmented-control.tsx';
import { Switch } from '@/components/ui/switch.tsx';

import { BIO_PREFIX_LIMIT, type Settings, type Theme } from './settings.ts';
import { saveSettings } from './useSettings.ts';

const THEMES: readonly { value: Theme; label: string }[] = [
    { value: 'system', label: 'System' },
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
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
                            void saveSettings({ ...settings, theme });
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
                            void saveSettings({
                                ...settings,
                                restoreOnQuitOrSleep,
                            });
                        }}
                    />
                </Row>
            </Section>
            <Section title="Bio">
                <Row
                    label="Bio prefix"
                    description="Shown before Artist — Title."
                >
                    <BioPrefixInput
                        key={settings.bioPrefix}
                        settings={settings}
                    />
                </Row>
            </Section>
        </>
    );
}

/**
 * Edits the prefix as typed, and saves it when the field is left or Enter is pressed. Keyed
 * by the prefix kept, so a save that comes back trimmed starts the field over.
 */
function BioPrefixInput({ settings }: { settings: Settings }) {
    const [draft, setDraft] = useState(settings.bioPrefix);

    const commit = () => {
        if (draft === settings.bioPrefix) {
            return;
        }
        void saveSettings({ ...settings, bioPrefix: draft }).then((saved) => {
            if (!saved) {
                setDraft(settings.bioPrefix);
            }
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
    children,
}: {
    label: string;
    description: string;
    children: ReactNode;
}) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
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
