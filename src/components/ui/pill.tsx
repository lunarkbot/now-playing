import { cva, type VariantProps } from 'class-variance-authority';
import type { ReactNode } from 'react';

const pillVariants = cva(
    'inline-flex h-[22px] w-fit shrink-0 items-center gap-1.5 rounded-full px-2.5 text-[11.5px] font-medium whitespace-nowrap before:size-1.5 before:rounded-full before:bg-current',
    {
        variants: {
            tone: {
                ok: 'bg-primary-subtle text-primary-subtle-foreground',
                neutral: 'bg-secondary text-muted-foreground',
                error: 'bg-error-subtle text-error-subtle-foreground',
            },
        },
    },
);

/** A status pill: a dot and a short word, in the tone of the state it names. */
export function Pill({
    tone,
    children,
}: VariantProps<typeof pillVariants> & { children: ReactNode }) {
    return <span className={pillVariants({ tone })}>{children}</span>;
}
