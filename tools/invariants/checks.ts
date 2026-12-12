import { basename } from 'node:path';

import ts from 'typescript';

import type { SourceFile } from './repository.ts';
import { lexRust } from './rust.ts';

/** One broken invariant, with the file to edit and a message that explains itself. */
export interface Failure {
    readonly check: string;
    readonly file: string;
    readonly message: string;
}

const TEST_FILE = /\.test\.tsx?$/;

const isFrontendSource = (path: string) =>
    /^src\/.*\.tsx?$/.test(path) && !TEST_FILE.test(path);

function parseTypeScript(file: SourceFile): ts.SourceFile {
    return ts.createSourceFile(
        file.path,
        file.text,
        ts.ScriptTarget.Latest,
        true,
        file.path.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
    );
}

// --- command-registration --------------------------------------------------

/** The `commands::<module>::<fn>` paths declared with `#[command]` in `src-tauri/src/commands/`. */
export function definedCommands(files: readonly SourceFile[]): string[] {
    return files
        .filter((file) =>
            /^src-tauri\/src\/commands\/[^/]+\.rs$/.test(file.path),
        )
        .flatMap((file) => {
            const module = basename(file.path, '.rs');
            const { code } = lexRust(file.text);
            return [
                ...code.matchAll(
                    /#\[(?:tauri::)?command\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*pub\s+(?:async\s+)?fn\s+(\w+)/g,
                ),
            ].map((match) => `commands::${module}::${match[1] ?? ''}`);
        });
}

/** The paths listed in `generate_handler![…]` in `src-tauri/src/lib.rs`. */
export function registeredCommands(libRs: string): string[] {
    const { code } = lexRust(libRs);
    const body = /generate_handler!\s*\[([^\]]*)\]/.exec(code)?.[1] ?? '';
    return body
        .split(',')
        .map((path) => path.trim())
        .filter((path) => path !== '');
}

/** Every `invoke('name')` in the frontend, outside tests. */
export function invokedCommands(
    files: readonly SourceFile[],
): { name: string; file: string }[] {
    return files
        .filter((file) => isFrontendSource(file.path))
        .flatMap((file) => {
            const found: { name: string; file: string }[] = [];
            const visit = (node: ts.Node): void => {
                if (
                    ts.isCallExpression(node) &&
                    ts.isIdentifier(node.expression) &&
                    node.expression.text === 'invoke'
                ) {
                    const [first] = node.arguments;
                    if (first !== undefined && ts.isStringLiteralLike(first)) {
                        found.push({ name: first.text, file: file.path });
                    }
                }
                ts.forEachChild(node, visit);
            };
            visit(parseTypeScript(file));
            return found;
        });
}

/** A command defined but not registered, registered but not defined, or invoked but absent. */
export function checkCommandRegistration(
    files: readonly SourceFile[],
    libRs: string,
): Failure[] {
    const defined = new Set(definedCommands(files));
    const registered = new Set(registeredCommands(libRs));
    const names = new Set(
        [...registered].map((path) => path.split('::').pop() ?? ''),
    );

    return [
        ...[...defined]
            .filter((path) => !registered.has(path))
            .map((path) => ({
                check: 'command-registration',
                file: 'src-tauri/src/lib.rs',
                message: `\`${path}\` is a #[command] but is not listed in \`generate_handler!\` in src-tauri/src/lib.rs. An unregistered command compiles and then fails at runtime on every \`invoke\` from the frontend; add it to the list.`,
            })),
        ...[...registered]
            .filter((path) => !defined.has(path))
            .map((path) => ({
                check: 'command-registration',
                file: 'src-tauri/src/lib.rs',
                message: `\`generate_handler!\` in src-tauri/src/lib.rs lists \`${path}\`, which is no #[command] in src-tauri/src/commands/. Remove the entry or restore the command.`,
            })),
        ...invokedCommands(files)
            .filter(({ name }) => !names.has(name))
            .map(({ name, file }) => ({
                check: 'command-registration',
                file,
                message: `invokes \`${name}\`, which no registered command answers. The call would reject at runtime; fix the name, or define and register the command in src-tauri/src/commands/ and src-tauri/src/lib.rs.`,
            })),
    ];
}

// --- host-budget -----------------------------------------------------------

const URL_HOST = /\b[a-z][a-z0-9+.-]*:\/\/([^/\s:?#'"{}`]+)/gi;
const BARE_HOST = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/i;
const FILE_LIKE =
    /\.(?:rs|ts|tsx|js|mjs|json|toml|dat|ico|png|svg|css|html|md|txt|exe)$/i;

/** Configs that go into the binary and decide what the app may load or call. */
const SHIPPED_CONFIG =
    /^src-tauri\/(?:tauri\.conf\.json|capabilities\/[^/]+\.json)$/;

/** Hosts named in the strings of shipped code and config: URLs, and bare host names. */
export function namedHosts(
    files: readonly SourceFile[],
): { host: string; file: string }[] {
    return files.flatMap((file) =>
        stringsOf(file).flatMap((text) => {
            const fromUrls = [...text.matchAll(URL_HOST)].map(
                (match) => match[1] ?? '',
            );
            const bare =
                BARE_HOST.test(text) && !FILE_LIKE.test(text) ? [text] : [];
            return [...fromUrls, ...bare]
                .map((host) => host.toLowerCase())
                .filter((host) => host !== '')
                .map((host) => ({ host, file: file.path }));
        }),
    );
}

function stringsOf(file: SourceFile): string[] {
    if (/^src-tauri\/src\/.*\.rs$/.test(file.path)) {
        const rust = lexRust(file.text);
        return rust.strings
            .filter(
                ({ line }) =>
                    !rust.testLines.some(
                        ([from, to]) => line >= from && line <= to,
                    ),
            )
            .map(({ text }) => text);
    }
    if (isFrontendSource(file.path)) {
        const found: string[] = [];
        const visit = (node: ts.Node): void => {
            if (
                ts.isStringLiteralLike(node) ||
                ts.isTemplateLiteralToken(node) ||
                ts.isJsxText(node)
            ) {
                found.push(node.text);
            }
            ts.forEachChild(node, visit);
        };
        visit(parseTypeScript(file));
        return found;
    }
    if (SHIPPED_CONFIG.test(file.path)) {
        return jsonStrings(JSON.parse(file.text));
    }
    return [];
}

/** Every string value in a parsed JSON document, skipping `$schema`, an editor hint. */
function jsonStrings(value: unknown): string[] {
    if (typeof value === 'string') return [value];
    if (Array.isArray(value)) return value.flatMap(jsonStrings);
    if (typeof value === 'object' && value !== null) {
        return Object.entries(value).flatMap(([key, inner]) =>
            key === '$schema' ? [] : jsonStrings(inner),
        );
    }
    return [];
}

/** A host in shipped code or config that is not on the reviewed list. */
export function checkHostBudget(
    files: readonly SourceFile[],
    allowed: ReadonlyMap<string, string>,
): Failure[] {
    const seen = new Set<string>();
    return namedHosts(files).flatMap(({ host, file }) => {
        const key = `${file} ${host}`;
        if (allowed.has(host) || seen.has(key)) return [];
        seen.add(key);
        return [
            {
                check: 'host-budget',
                file,
                message: `names the host \`${host}\`, which is not on the list in tools/invariants/budgets.ts. The app talks only to the Telegram Bot API, with no analytics or telemetry; remove the host, or add it to ALLOWED_HOSTS with the reason it is needed.`,
            },
        ];
    });
}

// --- capability-budget -----------------------------------------------------

/** A permission granted in `src-tauri/capabilities/` that is not on the reviewed list. */
export function checkCapabilities(
    capabilities: readonly SourceFile[],
    allowed: ReadonlyMap<string, string>,
): Failure[] {
    return capabilities.flatMap((file) => {
        const parsed: unknown = JSON.parse(file.text);
        const permissions =
            typeof parsed === 'object' &&
            parsed !== null &&
            'permissions' in parsed
                ? parsed.permissions
                : undefined;
        if (!Array.isArray(permissions)) {
            return [
                {
                    check: 'capability-budget',
                    file: file.path,
                    message:
                        'has no `permissions` array, so its grants cannot be checked. Give it one.',
                },
            ];
        }
        return permissions.flatMap((entry: unknown): Failure[] => {
            if (
                typeof entry === 'object' &&
                entry !== null &&
                Object.keys(entry).some((key) => key !== 'identifier')
            ) {
                return [
                    {
                        check: 'capability-budget',
                        file: file.path,
                        message: `grants ${JSON.stringify(entry)}, a permission with its own scope or settings. The list in tools/invariants/budgets.ts reviews permission identifiers only; a scoped entry needs that list, and this check, extended to review the scope too.`,
                    },
                ];
            }
            const id =
                typeof entry === 'string'
                    ? entry
                    : typeof entry === 'object' &&
                        entry !== null &&
                        'identifier' in entry
                      ? String(entry.identifier)
                      : JSON.stringify(entry);
            return allowed.has(id)
                ? []
                : [
                      {
                          check: 'capability-budget',
                          file: file.path,
                          message: `grants \`${id}\`, which is not on the list in tools/invariants/budgets.ts. Each permission is something a compromised page could do with the app's authority; remove it, or add it to ALLOWED_PERMISSIONS with the reason the frontend needs it.`,
                      },
                  ];
        });
    });
}
