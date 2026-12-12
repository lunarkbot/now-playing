/** A string literal found in a Rust file, by the 1-based line it starts on. */
export interface StringLiteral {
    readonly line: number;
    readonly text: string;
}

/** What the lexer finds in a Rust file. */
export interface RustFile {
    readonly strings: readonly StringLiteral[];
    /** The source with comments and literals blanked, newlines kept, offsets intact. */
    readonly code: string;
    /** Inclusive line ranges of test-only modules and impl blocks: `cfg(test)` or `cfg(all(test, …))`. */
    readonly testLines: readonly (readonly [number, number])[];
}

const IDENTIFIER = /\w/;

/**
 * Splits a Rust file into string literals and the code between them, without comments.
 *
 * @remarks
 * A lexer, not a parser: enough to keep a `//` inside a string, or the `'` of a
 * lifetime, from being read as the start of something else. Block comments nest,
 * as they do in Rust; raw strings end only at their own number of `#`.
 */
export function lexRust(text: string): RustFile {
    const strings: StringLiteral[] = [];
    const code = text.split('');
    const lineOf = lineLocator(text);
    const blank = (from: number, to: number) => {
        for (let k = from; k < to; k += 1) if (code[k] !== '\n') code[k] = ' ';
    };

    let i = 0;
    while (i < text.length) {
        const c = text[i];
        const next = text[i + 1];
        const before = text[i - 1] ?? '';

        if (c === '/' && next === '/') {
            const newline = text.indexOf('\n', i);
            const end = newline === -1 ? text.length : newline;
            blank(i, end);
            i = end;
            continue;
        }

        if (c === '/' && next === '*') {
            let depth = 1;
            let j = i + 2;
            while (j < text.length && depth > 0) {
                if (text[j] === '/' && text[j + 1] === '*') {
                    depth += 1;
                    j += 2;
                } else if (text[j] === '*' && text[j + 1] === '/') {
                    depth -= 1;
                    j += 2;
                } else {
                    j += 1;
                }
            }
            blank(i, j);
            i = j;
            continue;
        }

        // Length of a raw-string prefix here: `r`, or `br` / `cr`; 0 if none.
        const rawPrefix = IDENTIFIER.test(before)
            ? 0
            : c === 'r'
              ? 1
              : (c === 'b' || c === 'c') && next === 'r'
                ? 2
                : 0;
        if (rawPrefix > 0) {
            let k = i + rawPrefix;
            let hashes = 0;
            while (text[k] === '#') {
                hashes += 1;
                k += 1;
            }
            if (text[k] === '"') {
                const close = `"${'#'.repeat(hashes)}`;
                const end = text.indexOf(close, k + 1);
                const stop = end === -1 ? text.length : end + close.length;
                strings.push({
                    line: lineOf(i),
                    text: text.slice(k + 1, end === -1 ? text.length : end),
                });
                blank(i, stop);
                i = stop;
                continue;
            }
        }

        const quoted =
            c === '"' ||
            ((c === 'b' || c === 'c') &&
                next === '"' &&
                !IDENTIFIER.test(before));
        if (quoted) {
            const open = c === '"' ? i : i + 1;
            let j = open + 1;
            while (j < text.length && text[j] !== '"')
                j += text[j] === '\\' ? 2 : 1;
            strings.push({ line: lineOf(i), text: text.slice(open + 1, j) });
            blank(i, j + 1);
            i = j + 1;
            continue;
        }

        if (c === "'") {
            if (next === '\\') {
                const end = text.indexOf("'", i + 3);
                const stop = end === -1 ? text.length : end + 1;
                blank(i, stop);
                i = stop;
                continue;
            }
            const width = (text.codePointAt(i + 1) ?? 0) > 0xffff ? 2 : 1;
            if (text[i + 1 + width] === "'") {
                blank(i, i + 2 + width);
                i += 2 + width;
                continue;
            }
            // A lifetime or a label: `'a`, `'static`, `'outer:`.
        }

        i += 1;
    }

    const masked = code.join('');
    return { strings, code: masked, testLines: testModules(masked, lineOf) };
}

/** The line ranges of test-only modules and impl blocks in blanked Rust code. */
function testModules(
    code: string,
    lineOf: (offset: number) => number,
): [number, number][] {
    return [
        ...code.matchAll(
            /#\[cfg\((?:test|all\([^()]*\btest\b[^()]*\))\)\]\s*(?:#\[[^\]]*\]\s*)*(?:(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+|impl\b[^{;]*)\s*\{/g,
        ),
    ].map((match) => {
        let depth = 1;
        let j = match.index + match[0].length;
        while (j < code.length && depth > 0) {
            if (code[j] === '{') depth += 1;
            else if (code[j] === '}') depth -= 1;
            j += 1;
        }
        return [lineOf(match.index), lineOf(j - 1)];
    });
}

/** A function from a character offset to its 1-based line. */
function lineLocator(text: string): (offset: number) => number {
    const starts = [0];
    for (let i = 0; i < text.length; i += 1)
        if (text[i] === '\n') starts.push(i + 1);
    return (offset) => {
        let low = 0;
        let high = starts.length - 1;
        while (low < high) {
            const mid = (low + high + 1) >> 1;
            if ((starts[mid] ?? 0) <= offset) low = mid;
            else high = mid - 1;
        }
        return low + 1;
    };
}
