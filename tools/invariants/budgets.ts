/**
 * Every host the shipped code and config may name, each with the reason it is allowed.
 *
 * @remarks
 * The app talks to the Telegram Bot API and to nothing else: no analytics, no
 * telemetry. A new entry here is a reviewed decision, not a way to make a check pass.
 */
export const ALLOWED_HOSTS: ReadonlyMap<string, string> = new Map([
    [
        'api.telegram.org',
        "The Telegram Bot API, called with the user's own bot token: the one host the app sends data to",
    ],
    [
        'lunarkbot.github.io',
        'The Mini App on GitHub Pages: its URL goes to Telegram on a keyboard button the bot sends; the app never fetches it',
    ],
    [
        'telegram.org',
        "telegram-web-app.js, loaded by the Mini App inside Telegram's own client; Telegram updates it, so it is not vendored",
    ],
    [
        'localhost',
        'Vite dev server behind `tauri dev` (devUrl); the packaged app loads its bundled files',
    ],
    [
        'ipc.localhost',
        "Tauri's IPC channel between the window and Rust, named in the CSP; never leaves the machine",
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
