/**
 * Lays out and packs the MSIX from a release build: `node tools/msix/pack.ts`, run by
 * `just msix` after `tauri build --no-bundle`. The layout, which `just msix-install`
 * registers for testing, and the unsigned package (the Store signs it) go to
 * `src-tauri/target/msix`.
 */
import { execFileSync } from 'node:child_process';
import {
    copyFileSync,
    cpSync,
    existsSync,
    mkdirSync,
    readdirSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs';
import { join } from 'node:path';

const CONFIG = 'src-tauri/tauri.conf.json';
const SOURCE = 'src-tauri/msix';
const OUT = 'src-tauri/target/msix';
const LAYOUT = join(OUT, 'layout');

function isRecord(value: unknown): value is Record<string, unknown> {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * The app's version and executable name, as `tauri.conf.json` gives them.
 *
 * @throws If the config lacks either.
 */
function readConfig(): { version: string; binary: string } {
    const config: unknown = JSON.parse(readFileSync(CONFIG, 'utf8'));
    if (
        !isRecord(config) ||
        typeof config['version'] !== 'string' ||
        typeof config['mainBinaryName'] !== 'string'
    ) {
        throw new Error(`${CONFIG} lacks a version or a mainBinaryName.`);
    }
    return { version: config['version'], binary: config['mainBinaryName'] };
}

/**
 * The newest Windows SDK's x64 tool of this name.
 *
 * @throws If no installed Windows SDK has it.
 */
function sdkTool(name: string): string {
    const bin = join(
        process.env['ProgramFiles(x86)'] ?? 'C:\\Program Files (x86)',
        'Windows Kits',
        '10',
        'bin',
    );
    const versions = existsSync(bin)
        ? readdirSync(bin)
              .filter((entry) => /^10\.\d+\.\d+\.\d+$/.test(entry))
              .sort((a, b) => a.localeCompare(b, 'en', { numeric: true }))
        : [];
    const tool = versions
        .reverse()
        .map((version) => join(bin, version, 'x64', name))
        .find((path) => existsSync(path));
    if (tool === undefined) {
        throw new Error(
            `${name} not found under ${bin}: install the Windows SDK.`,
        );
    }
    return tool;
}

function run(tool: string, args: readonly string[]): void {
    execFileSync(tool, args, { stdio: 'inherit' });
}

const { version, binary } = readConfig();
const packageVersion = `${version}.0`;
const executable = `${binary}.exe`;
const manifest = readFileSync(join(SOURCE, 'AppxManifest.xml'), 'utf8').replace(
    /<!--[\s\S]*?-->/g,
    '',
);
const identityVersion = /<Identity\b[^>]*\bVersion="([^"]*)"/.exec(
    manifest,
)?.[1];
// The application and its startup task each name the executable.
const executables = [...manifest.matchAll(/\bExecutable="([^"]*)"/g)].map(
    (match) => match[1],
);
const mismatches = [
    // The Store takes a fourth part of 0 only, and orders packages by the version.
    identityVersion === packageVersion
        ? []
        : [`Identity Version="${packageVersion}"`],
    executables.length > 0 && executables.every((name) => name === executable)
        ? []
        : [`Executable="${executable}" everywhere`],
].flat();
if (mismatches.length > 0) {
    throw new Error(
        `${SOURCE}/AppxManifest.xml does not match ${CONFIG}; it needs ${mismatches.join(' and ')}.`,
    );
}

const built = join('src-tauri/target/release', executable);
if (!existsSync(built)) {
    throw new Error(
        `${built} not found: run \`pnpm exec tauri build --no-bundle\` first.`,
    );
}

rmSync(OUT, { recursive: true, force: true });
mkdirSync(LAYOUT, { recursive: true });
copyFileSync(built, join(LAYOUT, executable));
copyFileSync(
    join(SOURCE, 'AppxManifest.xml'),
    join(LAYOUT, 'AppxManifest.xml'),
);
cpSync(join(SOURCE, 'Assets'), join(LAYOUT, 'Assets'), { recursive: true });

// The logos' scale and targetsize files are found through resources.pri.
const makepri = sdkTool('makepri.exe');
const priConfig = join(OUT, 'priconfig.xml');
run(makepri, [
    'createconfig',
    '/cf',
    priConfig,
    '/dq',
    'en-US',
    '/pv',
    '10.0.0',
    '/o',
]);
// Its default splits the scales into resource packs, which only a bundle installs: one package
// keeps them all in its own resources.pri.
const defaultConfig = readFileSync(priConfig, 'utf8');
const singleConfig = defaultConfig.replace(
    /\s*<packaging\b[^>]*>[\s\S]*?<\/packaging>/,
    '',
);
if (singleConfig.includes('<packaging')) {
    throw new Error(
        `${priConfig}: its <packaging> section was not removed; makepri's output changed.`,
    );
}
writeFileSync(priConfig, singleConfig);
run(makepri, [
    'new',
    '/pr',
    LAYOUT,
    '/cf',
    priConfig,
    '/mn',
    join(LAYOUT, 'AppxManifest.xml'),
    '/of',
    join(LAYOUT, 'resources.pri'),
    '/o',
]);
rmSync(priConfig);

const msix = join(OUT, `${binary}_${packageVersion}_x64.msix`);
run(sdkTool('makeappx.exe'), ['pack', '/d', LAYOUT, '/p', msix, '/o']);
console.log(`\nPacked ${msix}\nLayout for \`just msix-install\`: ${LAYOUT}`);
