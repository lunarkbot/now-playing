/** `text` as a sentence: capitalized and closed with a period. */
export function sentence(text: string): string {
    const capitalized = text.charAt(0).toUpperCase() + text.slice(1);
    return capitalized.endsWith('.') ? capitalized : `${capitalized}.`;
}
