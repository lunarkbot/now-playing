import { getVersion } from '@tauri-apps/api/app';
import { ChevronRight, ExternalLink } from 'lucide-react';
import { useEffect, useState } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { cn } from '@/lib/utils.ts';

import { type Link, loadNotices, type Notices, openLink } from './about.ts';
import { Row, Section } from './layout.tsx';

/** The About page: what the app is, its legal pages, and the licenses of what it ships. */
export function About() {
    const [version, setVersion] = useState<string | null>(null);
    const [notices, setNotices] = useState<Notices | Error | null>(null);
    const [failed, setFailed] = useState<Link | null>(null);

    useEffect(() => {
        getVersion().then(setVersion, (error: unknown) => {
            console.error('getVersion failed:', error);
        });
        loadNotices().then(setNotices, (error: unknown) => {
            setNotices(
                error instanceof Error ? error : new Error(String(error)),
            );
        });
    }, []);

    const open = (link: Link) => {
        setFailed(null);
        void openLink(link).then((opened) => {
            if (!opened) {
                setFailed(link);
            }
        });
    };
    const described = (link: Link, description: string) =>
        failed === link ? 'Windows could not open the browser.' : description;

    return (
        <>
            <h1 className="text-[28px] leading-[34px] font-semibold tracking-[-0.01em]">
                About
            </h1>
            <Section title="Now Playing Status">
                <Row
                    label={version === null ? 'Version' : `Version ${version}`}
                    description={described(
                        'source',
                        'Free and open source under the MIT License. Not affiliated with Telegram.',
                    )}
                >
                    <Button
                        onClick={() => {
                            open('source');
                        }}
                    >
                        <ExternalLink />
                        Source code
                    </Button>
                </Row>
            </Section>
            <Section title="Legal">
                <Row
                    label="Privacy policy"
                    description={described(
                        'privacy',
                        'What the app reads, sends and keeps.',
                    )}
                >
                    <Button
                        onClick={() => {
                            open('privacy');
                        }}
                    >
                        <ExternalLink />
                        Open
                    </Button>
                </Row>
                <Row
                    label="Impressum"
                    description={described(
                        'impressum',
                        'Who publishes the app, and how to reach them.',
                    )}
                >
                    <Button
                        onClick={() => {
                            open('impressum');
                        }}
                    >
                        <ExternalLink />
                        Open
                    </Button>
                </Row>
            </Section>
            <Section title="Third-party licenses">
                {notices === null ? (
                    <p className="px-[18px] py-[14px] text-xs text-muted-foreground">
                        Loading…
                    </p>
                ) : notices instanceof Error ? (
                    <p className="px-[18px] py-[14px] text-xs text-muted-foreground">
                        The licenses could not be loaded.
                    </p>
                ) : (
                    notices.packages.map((item) => (
                        <Notice
                            key={`${item.name}@${item.version ?? ''}`}
                            name={item.name}
                            version={item.version}
                            license={item.license}
                            texts={item.texts.map(
                                (index) => notices.texts[index] ?? '',
                            )}
                        />
                    ))
                )}
            </Section>
        </>
    );
}

/** One package: its name and license, and its license texts once opened. */
function Notice({
    name,
    version,
    license,
    texts,
}: {
    name: string;
    version: string | null;
    license: string;
    texts: readonly string[];
}) {
    const [open, setOpen] = useState(false);
    return (
        <div className="border-t border-border first:border-t-0">
            <button
                type="button"
                aria-expanded={open}
                onClick={() => {
                    setOpen(!open);
                }}
                className="flex w-full items-center gap-2 px-[18px] py-2.5 text-left hover:bg-accent"
            >
                <ChevronRight
                    className={cn(
                        'size-3.5 shrink-0 text-muted-foreground transition-transform',
                        open && 'rotate-90',
                    )}
                />
                <span className="min-w-0 flex-1 truncate font-medium">
                    {name}
                    {version !== null && (
                        <span className="ml-1.5 font-normal text-muted-foreground">
                            {version}
                        </span>
                    )}
                </span>
                <span className="shrink-0 text-xs text-muted-foreground">
                    {license}
                </span>
            </button>
            {open && (
                <div className="flex flex-col gap-3 px-[18px] pb-3.5">
                    {texts.map((text) => (
                        <pre
                            key={text}
                            className="rounded-md bg-layer p-3 font-mono text-[11px] leading-[1.45] whitespace-pre-wrap text-muted-foreground"
                        >
                            {text}
                        </pre>
                    ))}
                </div>
            )}
        </div>
    );
}
