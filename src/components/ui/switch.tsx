import { cn } from '@/lib/utils.ts';

/** A Windows 11 toggle switch: an outlined track when off, filled with the accent when on. */
export function Switch({
    checked,
    onCheckedChange,
    label,
    disabled = false,
}: {
    checked: boolean;
    onCheckedChange: (checked: boolean) => void;
    label: string;
    disabled?: boolean;
}) {
    return (
        <button
            type="button"
            role="switch"
            aria-checked={checked}
            aria-label={label}
            disabled={disabled}
            onClick={() => {
                onCheckedChange(!checked);
            }}
            className={cn(
                'relative h-5 w-10 shrink-0 rounded-full border outline-none focus-visible:ring-2 focus-visible:ring-ring',
                checked
                    ? 'border-primary bg-primary'
                    : 'border-muted-foreground bg-transparent',
                disabled && 'opacity-40',
            )}
        >
            <span
                className={cn(
                    'absolute top-[3px] size-3 rounded-full transition-[left]',
                    checked
                        ? 'left-[23px] bg-primary-foreground'
                        : 'left-[3px] bg-muted-foreground',
                )}
            />
        </button>
    );
}
