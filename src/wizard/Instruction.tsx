import type { ReactNode } from 'react';

/** One numbered line of a step's instructions; goes in an `<ol>`. */
export function Instruction({
    number,
    children,
}: {
    number: number;
    children: ReactNode;
}) {
    return (
        <li className="flex items-start gap-3">
            <span className="flex size-[22px] shrink-0 items-center justify-center rounded-full bg-secondary text-[11.5px] font-semibold tabular-nums">
                {number}
            </span>
            <span className="leading-[22px]">{children}</span>
        </li>
    );
}
