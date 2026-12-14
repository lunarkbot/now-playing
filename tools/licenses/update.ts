/**
 * Writes the third-party license texts the About page shows: `node tools/licenses/update.ts`,
 * run by `just licenses` after a dependency changes.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';

import { collect, NOTICES_PATH, render } from './notices.ts';

const notices = collect(process.cwd());
mkdirSync(dirname(NOTICES_PATH), { recursive: true });
writeFileSync(NOTICES_PATH, render(notices));
console.log(
    `${String(notices.packages.length)} packages, ${String(notices.texts.length)} texts -> ${NOTICES_PATH}`,
);
