import { readFileSync } from 'node:fs';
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
});

describe('host-budget', () => {
    const allowed = new Map([['api.telegram.org', 'test']]);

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
});

describe('the repository', async () => {
    const files = await readRepository(root);
    const capabilities = files.filter((file) =>
        file.path.startsWith('src-tauri/capabilities/'),
    );

    it('reads the files the checks are meant to read', () => {
        // A walk that finds nothing would pass every check below.
        expect(files.map((file) => file.path)).toContain(
            'src-tauri/src/lib.rs',
        );
        expect(capabilities.length).toBeGreaterThan(0);
        expect(namedHosts(files).map(({ host }) => host)).toContain(
            'localhost',
        );
    });

    it('breaks no invariant', () => {
        const failures = [
            ...checkCommandRegistration(files, read('src-tauri/src/lib.rs')),
            ...checkHostBudget(files, ALLOWED_HOSTS),
            ...checkCapabilities(capabilities, ALLOWED_PERMISSIONS),
        ].map(({ check, file, message }) => `${file} [${check}] ${message}`);
        expect(failures).toEqual([]);
    });
});
