/**
 * Renders the package's logos from the app icon into `src-tauri/msix/Assets`:
 * `node tools/icons/store-assets.ts`. Run by `just icons`.
 */
import { execFileSync } from 'node:child_process';
import {
    copyFileSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const ICON = 'src-tauri/icons/icon.svg';
const ASSETS = 'src-tauri/msix/Assets';
const VIEW_BOX = 'viewBox="0 0 100 100"';
/** The medium tile shows the icon at half its width, as Windows draws other apps' tiles. */
const PADDED_VIEW_BOX = 'viewBox="-50 -50 200 200"';

/** One logo file: its name as the manifest's resource qualifiers spell it, and its size. */
interface Logo {
    readonly file: string;
    readonly size: number;
    readonly padded: boolean;
}

// The taskbar and Start take the `targetsize` files; without the unplated ones Windows
// draws the icon on a plate of the accent color.
const LOGOS: readonly Logo[] = [
    { file: 'Square44x44Logo.scale-100.png', size: 44, padded: false },
    { file: 'Square44x44Logo.scale-200.png', size: 88, padded: false },
    ...[16, 24, 32, 48, 256].flatMap((size) => [
        {
            file: `Square44x44Logo.targetsize-${String(size)}.png`,
            size,
            padded: false,
        },
        {
            file: `Square44x44Logo.targetsize-${String(size)}_altform-unplated.png`,
            size,
            padded: false,
        },
    ]),
    { file: 'Square150x150Logo.scale-100.png', size: 150, padded: true },
    { file: 'Square150x150Logo.scale-200.png', size: 300, padded: true },
    { file: 'StoreLogo.scale-100.png', size: 50, padded: false },
    { file: 'StoreLogo.scale-200.png', size: 100, padded: false },
];

const tauri = createRequire(import.meta.url).resolve(
    '@tauri-apps/cli/tauri.js',
);

/**
 * Renders `svg` at each of `sizes` into `directory`, as `<size>x<size>.png`.
 *
 * @throws If the Tauri CLI fails.
 */
function render(
    svg: string,
    sizes: readonly number[],
    directory: string,
): void {
    execFileSync(
        process.execPath,
        [tauri, 'icon', svg, '--output', directory, '--png', sizes.join(',')],
        { stdio: 'inherit' },
    );
}

const icon = readFileSync(ICON, 'utf8');
if (!icon.includes(VIEW_BOX)) {
    throw new Error(
        `${ICON} no longer has ${VIEW_BOX}: update the padding in tools/icons/store-assets.ts.`,
    );
}

const work = mkdtempSync(join(tmpdir(), 'now-playing-store-'));
try {
    rmSync(ASSETS, { recursive: true, force: true });
    mkdirSync(ASSETS, { recursive: true });
    for (const padded of [false, true]) {
        const svg = join(work, padded ? 'padded.svg' : 'icon.svg');
        writeFileSync(
            svg,
            padded ? icon.replace(VIEW_BOX, PADDED_VIEW_BOX) : icon,
        );
        const logos = LOGOS.filter((logo) => logo.padded === padded);
        const frames = join(work, padded ? 'padded' : 'plain');
        render(svg, [...new Set(logos.map((logo) => logo.size))], frames);
        for (const logo of logos) {
            const size = String(logo.size);
            copyFileSync(
                join(frames, `${size}x${size}.png`),
                join(ASSETS, logo.file),
            );
        }
    }
} finally {
    rmSync(work, { recursive: true, force: true });
}
