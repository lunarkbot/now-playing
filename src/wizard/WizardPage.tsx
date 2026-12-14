import type { ReactNode } from 'react';

import { Button } from '@/components/ui/button.tsx';
import { cn } from '@/lib/utils.ts';

/** The wizard's steps, in order, as the progress bar names them. */
const STEPS = ['Bot', 'Owner', 'Business', 'Emoji status', 'Emoji set'];

/** One step of the wizard: progress, heading, the step's content and Back / Continue. */
export function WizardPage({
    step,
    title,
    lead,
    canContinue,
    onContinue,
    continueLabel = 'Continue',
    onBack,
    children,
}: {
    /** The step's index in the wizard, from 0. */
    step: number;
    title: string;
    lead: string;
    /** "Continue" stays disabled until the step's check passes. */
    canContinue: boolean;
    onContinue: () => void;
    /** The forward button's text; the last step names what finishing does. */
    continueLabel?: string;
    /** Absent on the first step, which has no "Back". */
    onBack?: (() => void) | undefined;
    children: ReactNode;
}) {
    return (
        <div className="flex h-screen flex-col">
            <main className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto border-t border-border bg-layer px-10 pt-6 pb-6">
                <ol className="flex gap-1.5" aria-label="Setup steps">
                    {STEPS.map((label, index) => (
                        <li
                            key={label}
                            aria-current={index === step ? 'step' : undefined}
                            className="flex flex-1 flex-col gap-1.5"
                        >
                            <span
                                className={cn(
                                    'h-[3px] rounded-full',
                                    index <= step
                                        ? 'bg-primary-line'
                                        : 'bg-input',
                                )}
                            />
                            <span
                                className={cn(
                                    'text-xs',
                                    index === step
                                        ? 'font-semibold text-foreground'
                                        : 'text-muted-foreground',
                                )}
                            >
                                {label}
                            </span>
                        </li>
                    ))}
                </ol>
                <header className="mt-1.5 flex flex-col gap-1.5">
                    <span className="text-xs text-muted-foreground tabular-nums">
                        Step {step + 1} of {STEPS.length}
                    </span>
                    <h1 className="text-2xl leading-[30px] font-semibold tracking-[-0.01em]">
                        {title}
                    </h1>
                    <p className="text-[13.5px] leading-5 text-muted-foreground">
                        {lead}
                    </p>
                </header>
                {children}
            </main>
            <footer className="flex h-16 shrink-0 items-center justify-between border-t border-border bg-layer px-6">
                {onBack === undefined ? (
                    <span />
                ) : (
                    <Button variant="ghost" size="lg" onClick={onBack}>
                        Back
                    </Button>
                )}
                <Button
                    variant="primary"
                    size="lg"
                    disabled={!canContinue}
                    onClick={onContinue}
                >
                    {continueLabel}
                </Button>
            </footer>
        </div>
    );
}
