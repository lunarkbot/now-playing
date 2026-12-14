import type { ReactNode } from 'react';

import { cn } from '@/lib/utils.ts';

/** A titled group of rows in one card. */
export function Section({
    title,
    children,
}: {
    title: string;
    children: ReactNode;
}) {
    return (
        <section className="flex flex-col gap-2">
            <h2 className="text-[14px] font-semibold">{title}</h2>
            <div className="rounded-lg border border-border bg-card">
                {children}
            </div>
        </section>
    );
}

/** A setting: its label and description on the left, its control on the right. */
export function Row({
    label,
    description,
    disabled = false,
    children,
}: {
    label: string;
    description: ReactNode;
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
