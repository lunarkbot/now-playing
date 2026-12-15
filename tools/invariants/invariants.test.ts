import { readFileSync } from 'node:fs';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

import { ALLOWED_HOSTS, ALLOWED_PERMISSIONS } from './budgets.ts';
import {
    checkCapabilities,
    checkCommandRegistration,
    checkHostBudget,
    definedCommands,
    invokedCommands,
    namedHosts,
    type Failure,
} from './checks.ts';
import { readRepository, type SourceFile } from './repository.ts';

const root = fileURLToPath(new URL('../../', import.meta.url));
const read = (path: string) =>
    readFileSync(`${root}${path}`, 'utf8').replace(/\r\n/g, '\n');

const checks = (failures: Failure[]) =>
    failures.map((failure) => failure.check);

describe('command-registration', () => {
    const commands: SourceFile = {
        path: 'src-tauri/src/commands/telegram.rs',
        text: '#[command]\npub async fn set_bio() {}\n#[tauri::command]\npub fn get_status() {}\n',
    };
    const lib =
        'tauri::generate_handler![\n    commands::telegram::set_bio,\n    commands::telegram::get_status,\n]';
    const view: SourceFile = {
        path: 'src/settings/example.ts',
        text: "const a = await invoke<null>(\n    'set_bio',\n);",
    };

    it('reads definitions, registrations and invocations', () => {
        expect(definedCommands([commands])).toEqual([
            'commands::telegram::set_bio',
            'commands::telegram::get_status',
        ]);
        expect(invokedCommands([view])).toEqual([
            { name: 'set_bio', file: 'src/settings/example.ts' },
        ]);
        expect(checkCommandRegistration([commands, view], lib)).toEqual([]);
    });

    it('refuses a command left out of generate_handler!', () => {
        const partial = lib.replace(
            '    commands::telegram::get_status,\n',
            '',
        );
        expect(checks(checkCommandRegistration([commands], partial))).toEqual([
            'command-registration',
        ]);
    });

    it('refuses a registration with no command behind it', () => {
        const extra = lib.replace(']', '    commands::telegram::gone,\n]');
        expect(checks(checkCommandRegistration([commands], extra))).toEqual([
            'command-registration',
        ]);
    });

    it('refuses an invoke of a name nothing answers', () => {
        const typo = { ...view, text: view.text.replace('set_bio', 'setbio') };
        expect(checks(checkCommandRegistration([commands, typo], lib))).toEqual(
            ['command-registration'],
        );
    });

    it('does not count a command mentioned in a comment or a string', () => {
        const noise: SourceFile = {
            path: 'src-tauri/src/commands/noise.rs',
            text: '// #[command]\n// pub fn ghost() {}\nconst S: &str = "#[command] pub fn ghost";\n',
        };
        expect(definedCommands([noise])).toEqual([]);
    });

    it('reads a command with restricted visibility', () => {
        const scoped: SourceFile = {
            path: 'src-tauri/src/commands/media.rs',
            text: '#[tauri::command]\npub(crate) async fn current_track() {}\n',
        };
        expect(definedCommands([scoped])).toEqual([
            'commands::media::current_track',
        ]);
    });

    it('reads registrations behind attributes and a crate:: prefix', () => {
        const gated =
            'tauri::generate_handler![\n    #[cfg(windows)]\n    commands::telegram::set_bio,\n    crate::commands::telegram::get_status,\n]';
        expect(checkCommandRegistration([commands, view], gated)).toEqual([]);
    });

    it('refuses a command declared outside commands/<area>.rs', () => {
        const stray = (path: string): SourceFile => ({
            path,
            text: '#[tauri::command]\nfn greet() {}\n',
        });
        expect(
            checks(
                checkCommandRegistration(
                    [
                        stray('src-tauri/src/lib.rs'),
                        stray('src-tauri/src/commands/mod.rs'),
                    ],
                    lib.replace(/ {4}commands.*\n/g, ''),
                ),
            ),
        ).toEqual(['command-registration', 'command-registration']);
    });

    it('reads invoke through an alias and a namespace', () => {
        const aliased: SourceFile = {
            path: 'src/x.ts',
            text: "import { invoke as call } from '@tauri-apps/api/core';\nimport * as core from '@tauri-apps/api/core';\nawait call('setbio');\nawait core.invoke('getstatus');",
        };
        expect(invokedCommands([aliased])).toEqual([
            { name: 'setbio', file: 'src/x.ts' },
            { name: 'getstatus', file: 'src/x.ts' },
        ]);
    });

    it('refuses an invoke whose name is computed', () => {
        const computed: SourceFile = {
            path: 'src/x.ts',
            text: 'const call = (name: string) => invoke(name);',
        };
        expect(
            checks(checkCommandRegistration([commands, computed], lib)),
        ).toEqual(['command-registration']);
    });
});

describe('host-budget', () => {
    const allowed = new Map([
        ['api.telegram.org', { reason: 'test', files: ['src-tauri/src/'] }],
    ]);

    it('allows listed hosts, by URL and as a bare constant', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const H: &str = "api.telegram.org";\nconst U: &str = "https://api.telegram.org/bot";\n',
        };
        expect(checkHostBudget([rust], allowed)).toEqual([]);
    });

    it('refuses an unlisted host in Rust and in TypeScript', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const U: &str = "https://telemetry.example.com/v1";\n',
        };
        const view: SourceFile = {
            path: 'src/lib/x.ts',
            text: 'fetch(`https://api.segment.io/v1/${id}`);',
        };
        expect(checks(checkHostBudget([rust, view], allowed))).toEqual([
            'host-budget',
            'host-budget',
        ]);
    });

    it('refuses a host that only looks like an allowed one', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const U: &str = "https://api.telegram.org.evil.com/bot";\n',
        };
        expect(checks(checkHostBudget([rust], allowed))).toEqual([
            'host-budget',
        ]);
    });

    it('reads the shipped Tauri configs, except the editor schema', () => {
        const conf: SourceFile = {
            path: 'src-tauri/tauri.conf.json',
            text: JSON.stringify({
                $schema: 'https://schema.tauri.app/config/2',
                plugins: {
                    updater: { endpoints: ['https://updates.example.com/x'] },
                },
            }),
        };
        expect(checkHostBudget([conf], allowed).map((f) => f.message)).toEqual([
            expect.stringContaining('updates.example.com'),
        ]);
    });

    it('reads the package manifest, except its namespace names and comments', () => {
        const manifest: SourceFile = {
            path: 'src-tauri/msix/AppxManifest.xml',
            text: [
                '<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"',
                '  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10">',
                '  <!-- https://comment.example.com -->',
                '  <uap:Protocol Name="x" Target="https://attribute.example.com/x" />',
                '  <Logo>https://text.example.com/logo.png</Logo>',
                '</Package>',
            ].join('\n'),
        };
        expect(
            checkHostBudget([manifest], allowed).map((f) => f.message),
        ).toEqual([
            expect.stringContaining('attribute.example.com'),
            expect.stringContaining('text.example.com'),
        ]);
    });

    it('ignores test modules, test files, comments and file names', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: [
                '// https://comment.example.com',
                'const F: &str = "icons/tray.ico";',
                '#[cfg(test)]',
                'mod tests {',
                '    const E: &str = "https://fixture.example.com";',
                '}',
            ].join('\n'),
        };
        const spec: SourceFile = {
            path: 'src/x.test.ts',
            text: "const u = 'https://x.example.com';",
        };
        expect(checkHostBudget([rust, spec], allowed)).toEqual([]);
    });

    it('ignores test modules gated on more than test, or visible to the crate', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/smtc.rs',
            text: [
                '#[cfg(all(test, windows))]',
                'mod tests {',
                '    const E: &str = "https://fixture.example.com";',
                '}',
                '#[cfg(test)]',
                'pub(crate) mod support {',
                '    const E: &str = "https://support.example.com";',
                '}',
            ].join('\n'),
        };
        expect(checkHostBudget([rust], allowed)).toEqual([]);
    });

    it('still reads a module gated on not(test)', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/smtc.rs',
            text: '#[cfg(all(not(test), windows))]\nmod live {\n    const E: &str = "https://live.example.com";\n}\n',
        };
        expect(checks(checkHostBudget([rust], allowed))).toEqual([
            'host-budget',
        ]);
    });

    it('reads the host after the userinfo of a URL', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const U: &str = "https://api.telegram.org:x@evil.example.com/bot";\n',
        };
        expect(namedHosts([rust]).map(({ host }) => host)).toEqual([
            'evil.example.com',
        ]);
    });

    it('reads a listed host inside an escaped Rust string', () => {
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const S: &str = "{\\"url\\":\\"https://api.telegram.org\\"}\\n";\n',
        };
        expect(checkHostBudget([rust], allowed)).toEqual([]);
    });

    it('refuses hosts written without a scheme', () => {
        const conf: SourceFile = {
            path: 'src-tauri/tauri.conf.json',
            text: JSON.stringify({
                app: {
                    security: {
                        csp: "default-src 'self'; connect-src ipc: http://ipc.localhost cdn.example.com *.tracker.io https://img.example.com; img-src 'self'",
                    },
                },
            }),
        };
        const view: SourceFile = {
            path: 'src/lib/x.ts',
            text: "connect('socket.example.com:443');\nfetch('//analytics.example.com/e');",
        };
        expect(
            namedHosts([conf, view])
                .map(({ host }) => host)
                .filter((host) => host !== 'ipc.localhost'),
        ).toEqual([
            'img.example.com',
            'cdn.example.com',
            'tracker.io',
            'socket.example.com',
            'analytics.example.com',
        ]);
    });

    it('reads platform configs and nested capability files', () => {
        const files: SourceFile[] = [
            {
                path: 'src-tauri/tauri.windows.conf.json',
                text: JSON.stringify({ x: 'https://a.example.com' }),
            },
            {
                path: 'src-tauri/capabilities/windows/main.json',
                text: JSON.stringify({ x: 'https://b.example.com' }),
            },
        ];
        expect(namedHosts(files).map(({ host }) => host)).toEqual([
            'a.example.com',
            'b.example.com',
        ]);
    });

    it('reads the attributes of the shipped pages, not their text', () => {
        const page: SourceFile = {
            path: 'mini-app/index.html',
            text: `<meta content="script-src 'self' https://telegram.org" />\n<script src='https://cdn.example.com/sdk.js'></script>\n<p>Telegram.WebApp sets it.</p>\n<script type="module" src="./src/main.ts"></script>`,
        };
        expect(namedHosts([page]).map(({ host }) => host)).toEqual([
            'telegram.org',
            'cdn.example.com',
        ]);
    });

    it('reads unquoted attributes, inline scripts and inline styles', () => {
        const page: SourceFile = {
            path: 'index.html',
            text: [
                '<script src=https://a.example.com/s.js></script>',
                "<script>fetch('https://b.example.com/e');</script>",
                '<style>@import url(https://c.example.com/x.css);</style>',
            ].join('\n'),
        };
        expect(namedHosts([page]).map(({ host }) => host)).toEqual([
            'a.example.com',
            'b.example.com',
            'c.example.com',
        ]);
    });

    it('reads the shipped style sheets', () => {
        const sheet: SourceFile = {
            path: 'mini-app/src/style.css',
            text: [
                "@import 'https://a.example.com/x.css';",
                '@font-face { src: url(//b.example.com/f.woff2); }',
                "body { font-family: 'Segoe UI', system-ui; }",
                "@font-face { src: url('./fonts/Inter.woff2'); }",
            ].join('\n'),
        };
        expect(namedHosts([sheet]).map(({ host }) => host)).toEqual([
            'a.example.com',
            'b.example.com',
        ]);
    });

    it('refuses a listed host outside the files its entry allows', () => {
        const view: SourceFile = {
            path: 'mini-app/src/main.ts',
            text: "fetch('https://api.telegram.org/bot');",
        };
        const rust: SourceFile = {
            path: 'src-tauri/src/telegram.rs',
            text: 'const U: &str = "https://api.telegram.org/bot";\n',
        };
        const failures = checkHostBudget([view, rust], allowed);
        expect(failures.map(({ file }) => file)).toEqual([
            'mini-app/src/main.ts',
        ]);
        expect(failures[0]?.message).toContain('allows only in src-tauri/src/');
        const scoped = new Map([
            ['x.example.com', { reason: 'test', files: ['src/lib/x.ts'] }],
        ]);
        const elsewhere: SourceFile = {
            path: 'src/lib/xy.ts',
            text: "fetch('https://x.example.com');",
        };
        expect(checks(checkHostBudget([elsewhere], scoped))).toEqual([
            'host-budget',
        ]);
    });

    it("reads the Mini App's code like the app's", () => {
        const view: SourceFile = {
            path: 'mini-app/src/main.ts',
            text: "fetch('https://analytics.example.com/e');",
        };
        expect(checks(checkHostBudget([view], allowed))).toEqual([
            'host-budget',
        ]);
    });
});

describe('capability-budget', () => {
    const allowed = new Map([['core:default', 'test']]);
    const capability = (permissions: unknown[]): SourceFile => ({
        path: 'src-tauri/capabilities/default.json',
        text: JSON.stringify({ permissions }),
    });

    it('allows listed permissions, as strings and as objects', () => {
        expect(
            checkCapabilities(
                [capability(['core:default', { identifier: 'core:default' }])],
                allowed,
            ),
        ).toEqual([]);
    });

    it('refuses an unlisted permission', () => {
        expect(
            checks(checkCapabilities([capability(['fs:default'])], allowed)),
        ).toEqual(['capability-budget']);
    });

    it('refuses a listed permission given a scope of its own', () => {
        const scoped = {
            identifier: 'core:default',
            allow: [{ path: '$HOME/**' }],
        };
        expect(
            checks(checkCapabilities([capability([scoped])], allowed)),
        ).toEqual(['capability-budget']);
    });

    it('refuses a capability open to remote origins', () => {
        const remote: SourceFile = {
            path: 'src-tauri/capabilities/default.json',
            text: JSON.stringify({
                permissions: ['core:default'],
                remote: { urls: ['http://localhost:*'] },
            }),
        };
        expect(checks(checkCapabilities([remote], allowed))).toEqual([
            'capability-budget',
        ]);
    });

    it('refuses a capability file it cannot read', () => {
        const toml: SourceFile = {
            path: 'src-tauri/capabilities/extra.toml',
            text: 'identifier = "extra"\npermissions = ["fs:default"]\n',
        };
        expect(checks(checkCapabilities([toml], allowed))).toEqual([
            'capability-budget',
        ]);
    });

    it('reads capabilities inlined in a Tauri config', () => {
        const conf = (capabilities: unknown[]): SourceFile => ({
            path: 'src-tauri/tauri.windows.conf.json',
            text: JSON.stringify({ app: { security: { capabilities } } }),
        });
        expect(checkCapabilities([conf(['default'])], allowed)).toEqual([]);
        expect(
            checkCapabilities(
                [conf([{ identifier: 'x', permissions: ['fs:default'] }])],
                allowed,
            ).map((f) => f.message),
        ).toEqual([expect.stringContaining('fs:default')]);
    });
});

describe('readRepository', () => {
    it('skips build output by path, not by a directory name met anywhere', async () => {
        const dir = await mkdtemp(join(tmpdir(), 'invariants-'));
        try {
            for (const path of ['src/icons', 'src-tauri/icons']) {
                await mkdir(join(dir, path), { recursive: true });
                await writeFile(join(dir, path, 'x.ts'), '');
            }
            const paths = (await readRepository(dir)).map(({ path }) => path);
            expect(paths).toEqual(['src/icons/x.ts']);
        } finally {
            await rm(dir, { recursive: true, force: true });
        }
    });
});

describe('the repository', async () => {
    const files = await readRepository(root);
    const capabilities = files.filter((file) =>
        file.path.startsWith('src-tauri/capabilities/'),
    );

    it('reads the files the checks are meant to read', () => {
        // A walk that finds nothing would pass every check below.
        expect(files.map((file) => file.path)).toEqual(
            expect.arrayContaining([
                'src-tauri/src/lib.rs',
                'src/index.css',
                'mini-app/src/style.css',
                'mini-app/privacy/index.html',
                'src-tauri/msix/AppxManifest.xml',
            ]),
        );
        expect(capabilities.length).toBeGreaterThan(0);
        expect(namedHosts(files).map(({ host }) => host)).toEqual(
            expect.arrayContaining(['localhost', 'telegram.org']),
        );
    });

    // A test in tools/ runs on every commit, whichever side of the pair changed.
    it('has the Mini App send the answer the app reads', () => {
        const page = /export const ACCESS_GRANTED = '([^']+)';/.exec(
            read('mini-app/src/access.ts'),
        )?.[1];
        const app = /pub const GRANTED: &str = "([^"]+)";/.exec(
            read('src-tauri/src/emoji_access.rs'),
        )?.[1];
        expect(page).toMatch(/\S/);
        expect(page).toBe(app);
    });

    it('breaks no invariant', () => {
        const failures = [
            ...checkCommandRegistration(files, read('src-tauri/src/lib.rs')),
            ...checkHostBudget(files, ALLOWED_HOSTS),
            ...checkCapabilities(files, ALLOWED_PERMISSIONS),
        ].map(({ check, file, message }) => `${file} [${check}] ${message}`);
        expect(failures).toEqual([]);
    });
});
