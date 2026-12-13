import { cn } from '@/lib/utils.ts';

/** A row of options, one of them chosen: a radio group drawn as a segmented track. */
export function SegmentedControl<T extends string>({
    value,
    options,
    onValueChange,
    label,
    disabled = false,
}: {
    value: T;
    options: readonly { value: T; label: string }[];
    onValueChange: (value: T) => void;
    label: string;
    disabled?: boolean;
}) {
    return (
        <div
            role="radiogroup"
            aria-label={label}
            aria-disabled={disabled}
            className={cn(
                'inline-flex shrink-0 gap-0.5 rounded-md bg-secondary p-0.5',
                disabled && 'opacity-40',
            )}
        >
            {options.map((option) => {
                const chosen = option.value === value;
                return (
                    <button
                        key={option.value}
                        type="button"
                        role="radio"
                        aria-checked={chosen}
                        disabled={disabled}
                        onClick={() => {
                            if (!chosen) {
                                onValueChange(option.value);
                            }
                        }}
                        className={cn(
                            'h-7 rounded-sm px-3 text-[12.5px] text-foreground outline-none focus-visible:ring-2 focus-visible:ring-ring',
                            chosen &&
                                'bg-segmented-active font-medium shadow-[0_1px_2px_rgba(0,0,0,0.14)]',
                        )}
                    >
                        {option.label}
                    </button>
                );
            })}
        </div>
    );
}
