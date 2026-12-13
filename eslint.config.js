// @ts-check
import js from '@eslint/js';
import prettier from 'eslint-config-prettier';
import reactHooks from 'eslint-plugin-react-hooks';
import reactRefresh from 'eslint-plugin-react-refresh';
import { defineConfig } from 'eslint/config';
import globals from 'globals';
import tseslint from 'typescript-eslint';

export default defineConfig(
    { ignores: ['dist', 'mini-app/dist', 'src-tauri', 'coverage'] },
    {
        // The type-checked sets: the untyped ones cannot see an `any` that arrives
        // from a library's declarations, or a promise nobody awaits.
        extends: [
            js.configs.recommended,
            tseslint.configs.strictTypeChecked,
            tseslint.configs.stylisticTypeChecked,
        ],
        files: ['**/*.{ts,tsx}'],
        languageOptions: {
            ecmaVersion: 2022,
            globals: globals.browser,
            parserOptions: {
                // `tools/` and `vite.config.ts` resolve through the reference to
                // `tsconfig.node.json`.
                projectService: true,
                tsconfigRootDir: import.meta.dirname,
            },
        },
        plugins: {
            'react-hooks': reactHooks,
            'react-refresh': reactRefresh,
        },
        rules: {
            ...reactHooks.configs.recommended.rules,
            'react-refresh/only-export-components': [
                'error',
                { allowConstantExport: true },
            ],
            // Under `verbatimModuleSyntax` a value import used only as a type survives
            // into the bundle together with its module.
            '@typescript-eslint/consistent-type-imports': [
                'error',
                { prefer: 'type-imports', fixStyle: 'inline-type-imports' },
            ],
            // `import { type A }` still compiles to a bare `import '…'`.
            '@typescript-eslint/no-import-type-side-effects': 'error',
            // `@ts-expect-error` with a description is the same act as `@ts-ignore`.
            '@typescript-eslint/ban-ts-comment': [
                'error',
                {
                    'ts-expect-error': true,
                    'ts-ignore': true,
                    'ts-nocheck': true,
                    'ts-check': false,
                },
            ],
        },
    },
    prettier,
);
