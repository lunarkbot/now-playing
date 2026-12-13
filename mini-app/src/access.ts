/**
 * What the page sends the bot once the owner allowed emoji status access.
 *
 * @remarks
 * The app reads exactly this string (`GRANTED` in `src-tauri/src/emoji_access.rs`); a test
 * in tools/invariants holds the two together.
 */
export const ACCESS_GRANTED = 'emoji-status-access:allowed';

/** The Mini App API version that brought `requestEmojiStatusAccess`. */
const EMOJI_STATUS_API = '8.0';

/** The parts of `Telegram.WebApp` the page calls. */
export interface WebApp {
    readonly platform: string;
    ready(): void;
    isVersionAtLeast(version: string): boolean;
    requestEmojiStatusAccess(callback: (allowed: boolean) => void): void;
    sendData(data: string): void;
}

/** Where the page finds itself: inside a Telegram that can grant access, or not. */
export type Situation =
    | { readonly kind: 'ready'; readonly app: WebApp }
    | { readonly kind: 'outdated'; readonly app: WebApp }
    | { readonly kind: 'outside' };

function isRecord(value: unknown): value is Readonly<Record<string, unknown>> {
    return typeof value === 'object' && value !== null;
}

function isWebApp(value: unknown): value is WebApp {
    return (
        isRecord(value) &&
        typeof value['platform'] === 'string' &&
        typeof value['ready'] === 'function' &&
        typeof value['isVersionAtLeast'] === 'function' &&
        typeof value['requestEmojiStatusAccess'] === 'function' &&
        typeof value['sendData'] === 'function'
    );
}

/** Reads `Telegram.WebApp`, set by `telegram-web-app.js`, from the given global object. */
export function situationOf(global: unknown): Situation {
    const telegram = isRecord(global) ? global['Telegram'] : undefined;
    const app = isRecord(telegram) ? telegram['WebApp'] : undefined;
    // The script runs in any browser too; there it reports the platform as `unknown`.
    if (!isWebApp(app) || app.platform === 'unknown') {
        return { kind: 'outside' };
    }
    return app.isVersionAtLeast(EMOJI_STATUS_API)
        ? { kind: 'ready', app }
        : { kind: 'outdated', app };
}
