import { describe, expect, it } from 'vitest';

import { situationOf } from './access.ts';

function webApp(platform: string, version: number) {
    return {
        platform,
        ready: () => undefined,
        isVersionAtLeast: (wanted: string) => version >= Number(wanted),
        requestEmojiStatusAccess: () => undefined,
        sendData: () => undefined,
    };
}

describe('situationOf', () => {
    it('is ready inside a Telegram with the emoji status API', () => {
        expect(
            situationOf({ Telegram: { WebApp: webApp('tdesktop', 8) } }).kind,
        ).toBe('ready');
    });

    it('is outdated inside an older Telegram', () => {
        expect(
            situationOf({ Telegram: { WebApp: webApp('android', 7) } }).kind,
        ).toBe('outdated');
    });

    it('is outside in a plain browser, where the script reports no platform', () => {
        expect(
            situationOf({ Telegram: { WebApp: webApp('unknown', 9) } }).kind,
        ).toBe('outside');
    });

    it('is outside when the script did not load or lacks a method', () => {
        expect(situationOf({}).kind).toBe('outside');
        expect(situationOf({ Telegram: {} }).kind).toBe('outside');
        const partial = { ...webApp('ios', 9), sendData: undefined };
        expect(situationOf({ Telegram: { WebApp: partial } }).kind).toBe(
            'outside',
        );
    });
});
