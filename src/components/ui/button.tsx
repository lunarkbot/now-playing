import { cva, type VariantProps } from 'class-variance-authority';
import type { ComponentProps } from 'react';

import { cn } from '@/lib/utils.ts';

const buttonVariants = cva(
    "inline-flex shrink-0 items-center justify-center gap-2 rounded-md text-[13px] font-medium whitespace-nowrap outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-45 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
    {
        variants: {
            variant: {
                primary:
                    'border border-primary bg-primary text-primary-foreground hover:border-primary-hover hover:bg-primary-hover',
                outline:
                    'border border-input bg-card text-foreground hover:bg-accent',
                ghost: 'border border-transparent text-foreground hover:bg-accent',
            },
            size: {
                default: 'h-8 px-3.5',
                lg: 'h-[38px] px-[18px]',
            },
        },
        defaultVariants: {
            variant: 'outline',
            size: 'default',
        },
    },
);

/** A button in the design's variants: primary (accent fill), outline and ghost. */
export function Button({
    className,
    variant,
    size,
    type = 'button',
    ...props
}: ComponentProps<'button'> & VariantProps<typeof buttonVariants>) {
    return (
        <button
            type={type}
            className={cn(buttonVariants({ variant, size, className }))}
            {...props}
        />
    );
}
