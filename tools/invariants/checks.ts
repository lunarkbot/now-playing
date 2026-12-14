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

/** Shipped TypeScript: the app's frontend and the Mini App's page. */
const isFrontendSource = (path: string) =>
    /^(?:mini-app\/)?src\/.*\.tsx?$/.test(path) && !TEST_FILE.test(path);

/** Shipped HTML: the app's window and the Mini App's pages. */
const isHtmlPage = (path: string) =>
    /^(?:mini-app\/(?:[\w-]+\/)*)?index\.html$/.test(path);

/** Shipped CSS: styles of the app and of the Mini App. */
const isStyleSheet = (path: string) =>
    /^(?:mini-app\/)?src\/.*\.css$/.test(path);

/** The value of every attribute, quoted or not: where a page names a script, a link or a CSP. */
const HTML_ATTRIBUTE =
    /\s[\w:-]+\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/g;

/** What CSS loads: the argument of `url(…)`, and every quoted string, which `@import` takes. */
const CSS_REFERENCE = /url\(\s*([^'")\s][^)\s]*)\s*\)|"([^"]*)"|'([^']*)'/g;

const isRustSource = (path: string) => /^src-tauri\/src\/.*\.rs$/.test(path);

/** The MSIX package's manifest. */
const isPackageManifest = (path: string) =>
    path === 'src-tauri/msix/AppxManifest.xml';

/**
 * The manifest as read for URLs: without comments, and without namespace declarations, whose
 * URIs name a schema and are never fetched. Its other values, such as `Windows.Desktop`, are
 * dotted names that would read as hosts, so only URLs are taken from it.
 */
function manifestForUrls(xml: string): string {
    return xml
        .replace(/<!--[\s\S]*?-->/g, '')
        .replace(/\sxmlns(?::[\w.-]+)?\s*=\s*"[^"]*"/g, '');
}

function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}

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

const COMMAND =
    /#\[(?:tauri::)?command\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)/g;

/** The `<area>` of `src-tauri/src/commands/<area>.rs`; `mod.rs` is no area. */
function commandArea(path: string): string | undefined {
    const area = /^src-tauri\/src\/commands\/([^/]+)\.rs$/.exec(path)?.[1];
    return area === 'mod' ? undefined : area;
}

function commandNames(rust: string): string[] {
    return [...lexRust(rust).code.matchAll(COMMAND)].map(
        (match) => match[1] ?? '',
    );
}

/** The `commands::<area>::<fn>` paths declared with `#[command]` in `src-tauri/src/commands/<area>.rs`. */
export function definedCommands(files: readonly SourceFile[]): string[] {
    return files.flatMap((file) => {
        const area = commandArea(file.path);
        return area === undefined
            ? []
            : commandNames(file.text).map(
                  (name) => `commands::${area}::${name}`,
              );
    });
}

/** The paths listed in `generate_handler![…]` in `src-tauri/src/lib.rs`, without attributes or `crate::`. */
export function registeredCommands(libRs: string): string[] {
    const code = lexRust(libRs).code.replace(/#\[[^\]]*\]/g, '');
    const body = /generate_handler!\s*\[([^\]]*)\]/.exec(code)?.[1] ?? '';
    return body
        .split(',')
        .map((path) => path.trim().replace(/^crate::/, ''))
        .filter((path) => path !== '');
}

/**
 * Every `invoke(…)` in the frontend, outside tests: by its literal name, or `undefined`
 * when the name is computed and cannot be checked.
 */
export function invokedCommands(
    files: readonly SourceFile[],
): { name: string | undefined; file: string }[] {
    return files
        .filter((file) => isFrontendSource(file.path))
        .flatMap((file) => {
            const source = parseTypeScript(file);
            const aliases = new Set(['invoke']);
            for (const statement of source.statements) {
                const bindings =
                    ts.isImportDeclaration(statement) &&
                    statement.importClause?.namedBindings;
                if (bindings && ts.isNamedImports(bindings)) {
                    for (const element of bindings.elements) {
                        if (element.propertyName?.text === 'invoke') {
                            aliases.add(element.name.text);
                        }
                    }
                }
            }

            const found: { name: string | undefined; file: string }[] = [];
            const visit = (node: ts.Node): void => {
                if (
                    ts.isCallExpression(node) &&
                    ((ts.isIdentifier(node.expression) &&
                        aliases.has(node.expression.text)) ||
                        (ts.isPropertyAccessExpression(node.expression) &&
                            node.expression.name.text === 'invoke'))
                ) {
                    const [first] = node.arguments;
                    found.push({
                        name:
                            first !== undefined && ts.isStringLiteralLike(first)
                                ? first.text
                                : undefined,
                        file: file.path,
                    });
                }
                ts.forEachChild(node, visit);
            };
            visit(source);
            return found;
        });
}

/**
 * A command defined but not registered, registered but not defined, declared where this
 * check cannot see it, or invoked by a name nothing answers or nothing can check.
 */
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
        ...files
            .filter(
                (file) =>
                    isRustSource(file.path) &&
                    commandArea(file.path) === undefined,
            )
            .flatMap((file) =>
                commandNames(file.text).map((name) => ({
                    check: 'command-registration',
                    file: file.path,
                    message: `declares the #[command] \`${name}\` outside src-tauri/src/commands/<area>.rs, where this check cannot match it to \`generate_handler!\`. Move it into a module there.`,
                })),
            ),
        ...invokedCommands(files).flatMap(({ name, file }) => {
            if (name === undefined) {
                return [
                    {
                        check: 'command-registration',
                        file,
                        message:
                            'calls `invoke` with a computed command name, which this check cannot match to a registered command. Pass the name as a string literal at the call site.',
                    },
                ];
            }
            return names.has(name)
                ? []
                : [
                      {
                          check: 'command-registration',
                          file,
                          message: `invokes \`${name}\`, which no registered command answers. The call would reject at runtime; fix the name, or define and register the command in src-tauri/src/commands/ and src-tauri/src/lib.rs.`,
                      },
                  ];
        }),
    ];
}

// --- host-budget -----------------------------------------------------------

/** The authority of a URL: what lies between `scheme://` and the path, query or fragment; a CSP ends a source with `;`. */
const URL_AUTHORITY = /\b[a-z][a-z0-9+.-]*:\/\/([^/\s?#;'"`{}\\]+)/gi;
/** A host written without a scheme, as CSP sources and socket addresses do: `//h`, `*.h`, `h:443`, `h/path`. */
const HOST_TOKEN =
    /^(?:\/\/)?(?:\*\.)?([a-z0-9.-]+)(?::(?:\d+|\*))?(?:\/\S*)?$/i;
const BARE_HOST = /^(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\.)+[a-z]{2,}$/i;
const FILE_LIKE =
    /\.(?:rs|ts|tsx|js|mjs|json|toml|dat|ico|png|svg|css|html|md|txt|exe)$/i;

const TAURI_CONFIG = /^src-tauri\/tauri(?:\.[a-z]+)?\.conf\.json$/;
const CAPABILITY_FILE = /^src-tauri\/capabilities\/.+$/;

/** The host of a URL authority: userinfo before the last `@` and a port after the last `:` dropped. */
function hostOf(authority: string): string {
    return authority.replace(/^.*@/, '').replace(/:[^:\]]*$/, '');
}

/**
 * Hosts named in the strings of shipped code and config: in URLs, and written bare. A page
 * or a style sheet is also read whole for URLs, which catches inline scripts and styles; the
 * package manifest is read for URLs only.
 *
 * @throws {SyntaxError} If a shipped JSON config does not parse.
 */
export function namedHosts(
    files: readonly SourceFile[],
): { host: string; file: string }[] {
    return files.flatMap((file) => {
        const strings = stringsOf(file);
        const whole =
            isHtmlPage(file.path) || isStyleSheet(file.path)
                ? [file.text]
                : isPackageManifest(file.path)
                  ? [manifestForUrls(file.text)]
                  : [];
        const fromUrls = [...strings, ...whole].flatMap((text) =>
            [...text.matchAll(URL_AUTHORITY)].map((match) =>
                hostOf(match[1] ?? ''),
            ),
        );
        const bare = strings.flatMap((text) =>
            text.split(/[\s;,\\]+/).flatMap((token) => {
                const host = HOST_TOKEN.exec(token)?.[1] ?? '';
                return BARE_HOST.test(host) && !FILE_LIKE.test(host)
                    ? [host]
                    : [];
            }),
        );
        const hosts = new Set(
            [...fromUrls, ...bare]
                .map((host) => host.toLowerCase())
                .filter((host) => host !== ''),
        );
        return [...hosts].map((host) => ({ host, file: file.path }));
    });
}

function stringsOf(file: SourceFile): string[] {
    if (isRustSource(file.path)) {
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
    if (isHtmlPage(file.path)) {
        return [...file.text.matchAll(HTML_ATTRIBUTE)].map(
            (match) => match[1] ?? match[2] ?? match[3] ?? '',
        );
    }
    if (isStyleSheet(file.path)) {
        return [...file.text.matchAll(CSS_REFERENCE)].map(
            (match) => match[1] ?? match[2] ?? match[3] ?? '',
        );
    }
    if (
        TAURI_CONFIG.test(file.path) ||
        (CAPABILITY_FILE.test(file.path) && file.path.endsWith('.json'))
    ) {
        return jsonStrings(JSON.parse(file.text));
    }
    return [];
}

/** Every string value in a parsed JSON document, skipping `$schema`, an editor hint. */
function jsonStrings(value: unknown): string[] {
    if (typeof value === 'string') return [value];
    if (Array.isArray(value)) return value.flatMap(jsonStrings);
    if (isRecord(value)) {
        return Object.entries(value).flatMap(([key, inner]) =>
            key === '$schema' ? [] : jsonStrings(inner),
        );
    }
    return [];
}

/** A host the shipped code may name, where it may name it, and why. */
export interface AllowedHost {
    readonly reason: string;
    /** Files by path, or every file under a directory given with a trailing `/`. */
    readonly files: readonly string[];
}

const covers = (scope: string, path: string) =>
    scope.endsWith('/') ? path.startsWith(scope) : path === scope;

/**
 * A host in shipped code or config that is not on the reviewed list, or is named outside
 * the files its entry allows.
 *
 * @throws {SyntaxError} If a shipped JSON config does not parse.
 */
export function checkHostBudget(
    files: readonly SourceFile[],
    allowed: ReadonlyMap<string, AllowedHost>,
): Failure[] {
    return namedHosts(files).flatMap(({ host, file }): Failure[] => {
        const entry = allowed.get(host);
        if (entry === undefined) {
            return [
                {
                    check: 'host-budget',
                    file,
                    message: `names the host \`${host}\`, which is not on the list in tools/invariants/budgets.ts. The app talks only to the Telegram Bot API, with no analytics or telemetry; remove the host, or add it to ALLOWED_HOSTS with the reason it is needed.`,
                },
            ];
        }
        if (entry.files.some((scope) => covers(scope, file))) return [];
        return [
            {
                check: 'host-budget',
                file,
                message: `names the host \`${host}\`, which tools/invariants/budgets.ts allows only in ${entry.files.join(', ')}. Each host is allowed where its reason holds; move the use there, or widen the entry with the reason it holds here too.`,
            },
        ];
    });
}

// --- capability-budget -----------------------------------------------------

/** The capabilities inlined in `app.security.capabilities`; plain strings there only name capability files. */
function inlinedCapabilities(config: unknown): unknown[] {
    const app = isRecord(config) ? config['app'] : undefined;
    const security = isRecord(app) ? app['security'] : undefined;
    const list: unknown = isRecord(security)
        ? security['capabilities']
        : undefined;
    return Array.isArray(list)
        ? list.filter((entry: unknown) => typeof entry !== 'string')
        : [];
}

function checkCapability(
    file: string,
    capability: unknown,
    allowed: ReadonlyMap<string, string>,
): Failure[] {
    const failure = (message: string): Failure => ({
        check: 'capability-budget',
        file,
        message,
    });
    if (!isRecord(capability)) {
        return [
            failure(
                'holds a capability that is not a single JSON object, so its grants cannot be checked. Write one capability per object.',
            ),
        ];
    }
    const remote =
        capability['remote'] === undefined
            ? []
            : [
                  failure(
                      'opens a capability to remote origins (`remote`), which tools/invariants/budgets.ts does not review. Remove it, or extend that list and this check to review the URLs first.',
                  ),
              ];
    const permissions = capability['permissions'];
    if (!Array.isArray(permissions)) {
        return [
            ...remote,
            failure(
                'has no `permissions` array, so its grants cannot be checked. Give it one.',
            ),
        ];
    }
    return [
        ...remote,
        ...permissions.flatMap((entry: unknown): Failure[] => {
            if (
                isRecord(entry) &&
                Object.keys(entry).some((key) => key !== 'identifier')
            ) {
                return [
                    failure(
                        `grants ${JSON.stringify(entry)}, a permission with its own scope or settings. The list in tools/invariants/budgets.ts reviews permission identifiers only; a scoped entry needs that list, and this check, extended to review the scope too.`,
                    ),
                ];
            }
            const id =
                typeof entry === 'string'
                    ? entry
                    : isRecord(entry) && 'identifier' in entry
                      ? String(entry['identifier'])
                      : JSON.stringify(entry);
            return allowed.has(id)
                ? []
                : [
                      failure(
                          `grants \`${id}\`, which is not on the list in tools/invariants/budgets.ts. Each permission is something a compromised page could do with the app's authority; remove it, or add it to ALLOWED_PERMISSIONS with the reason the frontend needs it.`,
                      ),
                  ];
        }),
    ];
}

/**
 * A permission granted in `src-tauri/capabilities/` or inlined in a Tauri config that is
 * not on the reviewed list, or a grant this check cannot read.
 *
 * @throws {SyntaxError} If a capability file or a Tauri config does not parse.
 */
export function checkCapabilities(
    files: readonly SourceFile[],
    allowed: ReadonlyMap<string, string>,
): Failure[] {
    return files.flatMap((file) => {
        if (CAPABILITY_FILE.test(file.path)) {
            if (!file.path.endsWith('.json')) {
                return [
                    {
                        check: 'capability-budget',
                        file: file.path,
                        message:
                            'is a capability file this check cannot read, and Tauri loads it all the same. Write it as JSON.',
                    },
                ];
            }
            return checkCapability(file.path, JSON.parse(file.text), allowed);
        }
        if (TAURI_CONFIG.test(file.path)) {
            return inlinedCapabilities(JSON.parse(file.text)).flatMap(
                (capability) => checkCapability(file.path, capability, allowed),
            );
        }
        return [];
    });
}
