/**
 * Collects the license texts of everything the app ships: the Rust crates in the binary,
 * the npm packages in the bundle, and what is bundled by hand. `just licenses` writes them
 * to {@link NOTICES_PATH} for the About page; a test keeps that file in step with the
 * lockfiles.
 */
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join } from 'node:path';

/** The generated file the About page shows, by repository-relative path. */
export const NOTICES_PATH = 'src/settings/notices/third-party.json';

/** Texts kept in the repository, for what carries none of its own. */
const TEXTS = 'tools/licenses/texts';

/** One shipped package and its license texts, by index into {@link Notices.texts}. */
export interface NoticePackage {
    readonly name: string;
    readonly version: string | null;
    readonly license: string;
    readonly texts: readonly number[];
}

/** What the About page lists: packages, and each distinct license text once. */
export interface Notices {
    readonly packages: readonly NoticePackage[];
    readonly texts: readonly string[];
}

/** A package as found, with the contents of its license files. */
export interface FoundPackage {
    readonly name: string;
    readonly version: string | null;
    readonly license: string;
    readonly texts: readonly string[];
}

/**
 * Crates published without a license file, and the text from their repository.
 * The WebView2 crates name no copyright holder in the crate; their repository does.
 */
const CRATE_TEXTS: ReadonlyMap<string, string> = new Map([
    ['alloc-stdlib', 'alloc-no-stdlib.txt'],
    ['selectors', 'mpl-2.0.txt'],
    ['webview2-com', 'webview2-rs.txt'],
    ['webview2-com-macros', 'webview2-rs.txt'],
    ['webview2-com-sys', 'webview2-rs.txt'],
]);

/** Shipped, but no dependency the lockfiles list. */
const BUNDLED: readonly {
    readonly name: string;
    readonly license: string;
    readonly file: string;
}[] = [
    { name: 'Inter', license: 'OFL-1.1', file: 'src/assets/fonts/OFL.txt' },
    {
        name: 'shadcn/ui',
        license: 'MIT',
        file: `${TEXTS}/shadcn-ui.txt`,
    },
    // webview2-com-sys links Microsoft's WebView2LoaderStatic.lib into the binary.
    {
        name: 'Microsoft WebView2 SDK',
        license: 'BSD-style',
        file: `${TEXTS}/webview2-sdk.txt`,
    },
];

/** Dev dependencies whose output ships: Tailwind's reset is in the bundled CSS. */
const BUNDLED_DEV_PACKAGES: readonly string[] = ['tailwindcss'];

const LICENSE_FILE =
    /^(?:licen[cs]e|copying|notice|copyright|unlicense)(?:[.-].*)?$/i;

const normalize = (text: string) => text.replace(/\r\n?/g, '\n').trim();

/**
 * Sorts the packages and stores each distinct text once.
 *
 * @throws If a package has no license text: shipping it without one breaks its license.
 */
export function compile(found: readonly FoundPackage[]): Notices {
    const texts: string[] = [];
    const indexes = new Map<string, number>();
    const sorted = [...found].sort(
        (a, b) =>
            a.name.localeCompare(b.name, 'en') ||
            (a.version ?? '').localeCompare(b.version ?? '', 'en'),
    );
    const packages = sorted.map((item) => {
        if (item.texts.length === 0) {
            throw new Error(
                `${item.name} ${item.version ?? ''} ships no license text: add one to ${TEXTS}`,
            );
        }
        return {
            name: item.name,
            version: item.version,
            license: item.license,
            // A crate's license-file may also be one of the files found by name.
            texts: [
                ...new Set(
                    item.texts.map((raw) => {
                        const text = normalize(raw);
                        let index = indexes.get(text);
                        if (index === undefined) {
                            index = texts.length;
                            texts.push(text);
                            indexes.set(text, index);
                        }
                        return index;
                    }),
                ),
            ],
        };
    });
    return { packages, texts };
}

/** The file {@link NOTICES_PATH} holds for `notices`. */
export const render = (notices: Notices) =>
    `${JSON.stringify(notices, null, 2)}\n`;

//region Cargo

/** The part of `cargo metadata` this reads. */
export interface CargoMetadata {
    readonly packages: readonly {
        readonly id: string;
        readonly name: string;
        readonly version: string;
        readonly license: string | null;
        readonly licenseFile: string | null;
        readonly manifestPath: string;
    }[];
    readonly root: string;
    readonly nodes: readonly {
        readonly id: string;
        readonly deps: readonly {
            readonly pkg: string;
            readonly normal: boolean;
        }[];
    }[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}

const optionalString = (value: unknown): string | null | undefined =>
    value === null || typeof value === 'string' ? value : undefined;

function records(value: unknown): Record<string, unknown>[] | undefined {
    return Array.isArray(value) && value.every(isRecord) ? value : undefined;
}

/** Reads `cargo metadata --format-version 1` output, or says what it lacks. */
export function parseCargoMetadata(value: unknown): CargoMetadata | Error {
    if (!isRecord(value) || !isRecord(value['resolve'])) {
        return new Error('cargo metadata: no resolve graph');
    }
    const root = value['resolve']['root'];
    const rawPackages = records(value['packages']);
    const rawNodes = records(value['resolve']['nodes']);
    if (typeof root !== 'string' || !rawPackages || !rawNodes) {
        return new Error('cargo metadata: no root, packages or nodes');
    }
    const packages = [];
    for (const item of rawPackages) {
        const { id, name, version, manifest_path: manifestPath } = item;
        const license = optionalString(item['license']);
        const licenseFile = optionalString(item['license_file']);
        if (
            typeof id !== 'string' ||
            typeof name !== 'string' ||
            typeof version !== 'string' ||
            typeof manifestPath !== 'string' ||
            license === undefined ||
            licenseFile === undefined
        ) {
            return new Error('cargo metadata: a package of the wrong shape');
        }
        packages.push({
            id,
            name,
            version,
            license,
            licenseFile,
            manifestPath,
        });
    }
    const nodes = [];
    for (const node of rawNodes) {
        const rawDeps = records(node['deps']);
        if (typeof node['id'] !== 'string' || !rawDeps) {
            return new Error('cargo metadata: a node of the wrong shape');
        }
        const deps = [];
        for (const dep of rawDeps) {
            const kinds = records(dep['dep_kinds']);
            if (typeof dep['pkg'] !== 'string' || !kinds) {
                return new Error(
                    'cargo metadata: a dependency of the wrong shape',
                );
            }
            deps.push({
                pkg: dep['pkg'],
                normal: kinds.some((kind) => kind['kind'] === null),
            });
        }
        nodes.push({ id: node['id'], deps });
    }
    return { packages, root, nodes };
}

/** The ids of the crates the app links: normal dependencies, followed from the root. */
export function shippedCrates(metadata: CargoMetadata): Set<string> {
    const deps = new Map(metadata.nodes.map((node) => [node.id, node.deps]));
    const seen = new Set<string>();
    const stack = [metadata.root];
    for (let id = stack.pop(); id !== undefined; id = stack.pop()) {
        for (const dep of deps.get(id) ?? []) {
            if (dep.normal && !seen.has(dep.pkg)) {
                seen.add(dep.pkg);
                stack.push(dep.pkg);
            }
        }
    }
    seen.delete(metadata.root);
    return seen;
}

function licenseFiles(directory: string): string[] {
    return readdirSync(directory, { withFileTypes: true })
        .filter((entry) => entry.isFile() && LICENSE_FILE.test(entry.name))
        .map((entry) => entry.name)
        .sort()
        .map((name) => readFileSync(join(directory, name), 'utf8'));
}

function crates(root: string): FoundPackage[] {
    const output = execFileSync(
        'cargo',
        [
            'metadata',
            '--format-version',
            '1',
            '--locked',
            '--filter-platform',
            'x86_64-pc-windows-msvc',
            '--manifest-path',
            'src-tauri/Cargo.toml',
        ],
        { cwd: root, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024 },
    );
    const metadata = parseCargoMetadata(JSON.parse(output));
    if (metadata instanceof Error) {
        throw metadata;
    }
    const shipped = shippedCrates(metadata);
    return metadata.packages
        .filter((item) => shipped.has(item.id))
        .map((item) => {
            const directory = dirname(item.manifestPath);
            const texts = licenseFiles(directory);
            if (item.licenseFile !== null) {
                texts.push(
                    readFileSync(join(directory, item.licenseFile), 'utf8'),
                );
            }
            const kept = CRATE_TEXTS.get(item.name);
            if (texts.length === 0 && kept !== undefined) {
                texts.push(readFileSync(join(root, TEXTS, kept), 'utf8'));
            }
            return {
                name: item.name,
                version: item.version,
                license: item.license ?? 'see the text',
                texts,
            };
        });
}

//endregion

//region npm

interface NpmPackage {
    readonly name: string;
    readonly version: string;
    readonly license: string;
    readonly dependencies: readonly string[];
}

/** @throws If `directory` holds no package.json of the expected shape. */
function readPackage(directory: string): NpmPackage {
    const value: unknown = JSON.parse(
        readFileSync(join(directory, 'package.json'), 'utf8'),
    );
    if (!isRecord(value)) {
        throw new Error(`${directory}: package.json is not an object`);
    }
    const { name, version, license, dependencies } = value;
    if (
        typeof name !== 'string' ||
        typeof version !== 'string' ||
        typeof license !== 'string'
    ) {
        throw new Error(
            `${directory}: package.json lacks a name, version or license`,
        );
    }
    return {
        name,
        version,
        license,
        dependencies: isRecord(dependencies) ? Object.keys(dependencies) : [],
    };
}

/**
 * Where Node resolves `name` from `directory`, through pnpm's links.
 *
 * @throws If it is not installed.
 */
function resolvePackage(directory: string, name: string): string {
    for (let at = directory; ; at = dirname(at)) {
        const candidate = join(at, 'node_modules', name);
        if (existsSync(join(candidate, 'package.json'))) {
            return realpathSync(candidate);
        }
        if (dirname(at) === at) {
            throw new Error(`${name} is not installed: run pnpm install`);
        }
    }
}

function npmPackages(root: string): FoundPackage[] {
    const found = new Map<string, FoundPackage>();
    const visit = (directory: string, follow: boolean) => {
        const item = readPackage(directory);
        const key = `${item.name}@${item.version}`;
        if (found.has(key)) {
            return;
        }
        found.set(key, {
            name: item.name,
            version: item.version,
            license: item.license,
            texts: licenseFiles(directory),
        });
        if (follow) {
            for (const dep of item.dependencies) {
                visit(resolvePackage(directory, dep), true);
            }
        }
    };
    const manifest: unknown = JSON.parse(
        readFileSync(join(root, 'package.json'), 'utf8'),
    );
    const dependencies =
        isRecord(manifest) && isRecord(manifest['dependencies'])
            ? Object.keys(manifest['dependencies'])
            : [];
    for (const dep of dependencies) {
        visit(resolvePackage(root, dep), true);
    }
    for (const name of BUNDLED_DEV_PACKAGES) {
        visit(resolvePackage(root, name), false);
    }
    return [...found.values()];
}

//endregion

/**
 * Reads the license texts of everything shipped, from the installed dependencies.
 *
 * @throws If `cargo metadata` fails, a dependency is not installed, or a package has no
 * license text.
 */
export function collect(root: string): Notices {
    const bundled = BUNDLED.map((item) => ({
        name: item.name,
        version: null,
        license: item.license,
        texts: [readFileSync(join(root, item.file), 'utf8')],
    }));
    return compile([...crates(root), ...npmPackages(root), ...bundled]);
}
