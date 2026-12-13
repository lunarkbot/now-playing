import { fileURLToPath, URL } from 'node:url';

import { defineConfig } from 'vite';

// The Mini App: a static page of its own, built to `mini-app/dist` for GitHub Pages.
export default defineConfig({
    root: fileURLToPath(new URL('.', import.meta.url)),
    // Relative asset paths: Pages serves the page under `/now-playing/`, a custom domain at `/`.
    base: './',
    build: {
        outDir: 'dist',
        emptyOutDir: true,
    },
});
