import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import {
    collect,
    compile,
    NOTICES_PATH,
    parseCargoMetadata,
    render,
    shippedCrates,
} from './notices.ts';

const root = fileURLToPath(new URL('../../', import.meta.url));

describe('third-party notices', () => {
    it('list what the lockfiles ship: run `just licenses` after a dependency changes', () => {
        const written = readFileSync(`${root}${NOTICES_PATH}`, 'utf8');
        expect(written.replace(/\r\n/g, '\n')).toBe(render(collect(root)));
    }, 120_000);

    it('keeps each distinct text once, in package order', () => {
        const notices = compile([
            { name: 'b', version: '1.0.0', license: 'MIT', texts: ['MIT b'] },
            {
                name: 'a',
                version: '2.0.0',
                license: 'MIT OR Apache-2.0',
                texts: ['Apache\r\n', 'MIT a'],
            },
            {
                name: 'c',
                version: '1.0.0',
                license: 'Apache-2.0',
                texts: ['Apache'],
            },
        ]);
        expect(notices).toEqual({
            packages: [
                {
                    name: 'a',
                    version: '2.0.0',
                    license: 'MIT OR Apache-2.0',
                    texts: [0, 1],
                },
                { name: 'b', version: '1.0.0', license: 'MIT', texts: [2] },
                {
                    name: 'c',
                    version: '1.0.0',
                    license: 'Apache-2.0',
                    texts: [0],
                },
            ],
            texts: ['Apache', 'MIT a', 'MIT b'],
        });
    });

    it('lists a text a package carries twice once', () => {
        const notices = compile([
            {
                name: 'a',
                version: '1.0.0',
                license: 'MIT',
                texts: ['MIT a', 'MIT a\r\n'],
            },
        ]);
        expect(notices.packages[0]?.texts).toEqual([0]);
    });

    it('refuses a package without a license text', () => {
        expect(() =>
            compile([
                { name: 'a', version: '1.0.0', license: 'MIT', texts: [] },
            ]),
        ).toThrow(/a 1\.0\.0 ships no license text/);
    });

    it('follows normal dependencies only, not build or dev ones', () => {
        const node = (id: string, deps: [string, string | null][]) => ({
            id,
            deps: deps.map(([pkg, kind]) => ({ pkg, dep_kinds: [{ kind }] })),
        });
        const metadata = parseCargoMetadata({
            packages: [],
            resolve: {
                root: 'app',
                nodes: [
                    node('app', [
                        ['linked', null],
                        ['build-tool', 'build'],
                        ['test-tool', 'dev'],
                    ]),
                    node('linked', [['deep', null]]),
                    node('build-tool', [['build-deep', null]]),
                    node('deep', [['app', null]]),
                ],
            },
        });
        if (metadata instanceof Error) {
            throw metadata;
        }
        expect([...shippedCrates(metadata)].sort()).toEqual(['deep', 'linked']);
    });

    it('refuses cargo metadata of another shape', () => {
        expect(parseCargoMetadata({ packages: [] })).toBeInstanceOf(Error);
        expect(
            parseCargoMetadata({
                packages: [{ id: 'a', name: 'a', version: '1', license: 1 }],
                resolve: { root: 'a', nodes: [] },
            }),
        ).toBeInstanceOf(Error);
    });
});
