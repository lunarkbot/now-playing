import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';

/** Joins conditional class names, the last of conflicting Tailwind utilities winning. */
export function cn(...inputs: ClassValue[]): string {
    return twMerge(clsx(inputs));
}
