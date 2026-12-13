/// <reference types="vitest/config" />
import { fileURLToPath, URL } from 'node:url';

import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

const host = process.env['TAURI_DEV_HOST'];

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
    plugins: [react(), tailwindcss()],
    // `@/` is `src/`, as `paths` in tsconfig.json and shadcn/ui's `components.json` have it.
    resolve: {
        alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) },
    },
    // Keeps Rust compiler errors on screen under `tauri dev`.
    clearScreen: false,
    server: {
        // `devUrl` in src-tauri/tauri.conf.json expects exactly this port.
        port: 1420,
        strictPort: true,
        host: host ?? false,
        // No key at all without a host: `exactOptionalPropertyTypes` refuses `undefined`.
        ...(host === undefined
            ? {}
            : { ws: { protocol: 'ws', host, port: 1421 } }),
        watch: {
            ignored: ['**/src-tauri/**'],
        },
    },
    test: {
        environment: 'node',
    },
});
