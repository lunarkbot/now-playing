import { Info, Trash2 } from 'lucide-react';

import { Bars } from '@/components/AppGlyph.tsx';
import { Switch } from '@/components/ui/switch.tsx';

import { Row, Section } from './layout.tsx';
import type { KnownPlayer, Settings } from './settings.ts';
import { removePlayer, saveSettings, setPlayerAllowed } from './useSettings.ts';

/** The Sources tab: every player seen, each allowed or not, and what kind of media to show. */
export function Sources({ settings }: { settings: Settings }) {
    return (
        <>
            <h1 className="text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
                Sources
            </h1>
            <section className="flex flex-col gap-2">
                <h2 className="text-[14px] font-semibold">
                    Apps that can be shown
                </h2>
                {settings.players.length > 0 && (
                    <div className="rounded-lg border border-border bg-card">
                        {settings.players.map((player) => (
                            <PlayerRow key={player.appId} player={player} />
                        ))}
                    </div>
                )}
                <div className="flex items-start gap-2 px-0.5 text-xs text-muted-foreground">
                    <Info className="mt-px size-3.5 shrink-0" />
                    <span>
                        Every player the app has seen is listed here. Remove the
                        ones you don&apos;t need. Browsers are left out on
                        purpose: one entry would cover every tab, not just your
                        music.
                    </span>
                </div>
            </section>
            <Section title="Content">
                <Row
                    label="Music only"
                    description="Shows only what the player marks as music. A player that marks nothing is then never shown."
                >
                    <Switch
                        label="Music only"
                        checked={settings.musicOnly}
                        onCheckedChange={(musicOnly) => {
                            void saveSettings({ musicOnly });
                        }}
                    />
                </Row>
            </Section>
        </>
    );
}

function PlayerRow({ player }: { player: KnownPlayer }) {
    return (
        <div className="flex items-center gap-4 border-t border-border px-[18px] py-[14px] first:border-t-0">
            <span className="flex size-9 shrink-0 items-center justify-center rounded-[8px] bg-secondary text-primary-subtle-foreground">
                <Bars size={18} />
            </span>
            <div className="flex min-w-0 flex-1 flex-col gap-px">
                <span className="truncate font-medium">{player.name}</span>
                <span className="truncate font-mono text-xs text-muted-foreground">
                    {player.appId}
                </span>
            </div>
            <div className="flex items-center gap-2.5">
                <Switch
                    label={`Allow ${player.name}`}
                    checked={player.allowed}
                    onCheckedChange={(allowed) => {
                        setPlayerAllowed(player.appId, allowed);
                    }}
                />
                <button
                    type="button"
                    aria-label={`Remove ${player.name}`}
                    title="Remove"
                    onClick={() => {
                        removePlayer(player.appId);
                    }}
                    className="flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
                >
                    <Trash2 className="size-4" />
                </button>
            </div>
        </div>
    );
}
