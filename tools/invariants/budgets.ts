import type { AllowedHost } from './checks.ts';

/**
 * Every host the shipped code and config may name, the files that may name it, and why.
 *
 * @remarks
 * The app talks to the Telegram Bot API and to nothing else: no analytics, no
 * telemetry. A new entry here is a reviewed decision, not a way to make a check pass.
 * The scope keeps a host the Mini App needs out of the app, and the other way round.
 */
export const ALLOWED_HOSTS: ReadonlyMap<string, AllowedHost> = new Map([
    [
        'api.telegram.org',
        {
            reason: "The Telegram Bot API, called with the user's own bot token: the one host the app sends data to. The wizard names it in its copy",
            files: ['src-tauri/src/', 'src/wizard/BotStep.tsx'],
        },
    ],
    [
        'lunarkbot.github.io',
        {
            reason: 'The Mini App on GitHub Pages: its URL goes to Telegram on a keyboard button the bot sends; About opens its privacy policy in the browser. The app never fetches it',
            files: [
                'src-tauri/src/emoji_access.rs',
                'src-tauri/src/commands/about.rs',
            ],
        },
    ],
    [
        't.me',
        {
            reason: "The bot's page, opened in the user's browser so they can message it; and emoji pack links the user pastes, read only for the pack's name. The app itself never fetches it",
            files: ['src-tauri/src/setup.rs', 'src-tauri/src/emoji_packs.rs'],
        },
    ],
    [
        'telegram.org',
        {
            reason: "telegram-web-app.js, loaded by the Mini App inside Telegram's own client; Telegram updates it, so it is not vendored. The privacy policy links Telegram's own",
            files: ['mini-app/index.html', 'mini-app/privacy/index.html'],
        },
    ],
    [
        'docs.github.com',
        {
            reason: "A link in the privacy policy to GitHub's privacy statement, as GitHub Pages hosts the Mini App; nothing is loaded from it",
            files: ['mini-app/privacy/index.html'],
        },
    ],
    [
        'privacy.microsoft.com',
        {
            reason: "A link in the privacy policy to Microsoft's privacy statement, for what Windows, WebView2 and the Store report; nothing is loaded from it",
            files: ['mini-app/privacy/index.html'],
        },
    ],
    [
        'lunarkbot.dev',
        {
            reason: "Links to the developer's Impressum, in the privacy policy and on the About page, opened in the browser; nothing is loaded from it",
            files: [
                'mini-app/privacy/index.html',
                'src-tauri/src/commands/about.rs',
            ],
        },
    ],
    [
        'github.com',
        {
            reason: "The app's source code, opened in the browser from the About page and linked from the privacy policy; nothing is loaded from it",
            files: [
                'src-tauri/src/commands/about.rs',
                'mini-app/privacy/index.html',
            ],
        },
    ],
    [
        'localhost',
        {
            reason: 'Vite dev server behind `tauri dev` (devUrl); the packaged app loads its bundled files',
            files: ['src-tauri/tauri.conf.json'],
        },
    ],
    [
        'ipc.localhost',
        {
            reason: "Tauri's IPC channel between the window and Rust, named in the CSP; never leaves the machine",
            files: ['src-tauri/tauri.conf.json'],
        },
    ],
    [
        'emoji.localhost',
        {
            reason: "The app's own protocol for emoji pictures, served by Rust from its cache, named in the CSP; never leaves the machine",
            files: ['src-tauri/tauri.conf.json'],
        },
    ],
]);

/**
 * Every Tauri permission the windows may hold, each with the reason it is needed.
 *
 * @remarks
 * A capability is what a compromised page could do with the app's authority, so the
 * list stays as short as the frontend allows.
 */
export const ALLOWED_PERMISSIONS: ReadonlyMap<string, string> = new Map([
    ['core:default', 'Window, event and app basics every window uses'],
]);
