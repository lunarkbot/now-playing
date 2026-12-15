import { invoke } from '@tauri-apps/api/core';

/** Whether Windows starts the app at sign-in, and who may change that, as `autostart.rs` says. */
export type Autostart =
    'unavailable' | 'off' | 'on' | 'offByUser' | 'offByPolicy' | 'onByPolicy';

const STATES: readonly Autostart[] = [
    'unavailable',
    'off',
    'on',
    'offByUser',
    'offByPolicy',
    'onByPolicy',
];

/** Reads what `get_autostart` and `set_autostart` answer. */
export function parseAutostart(value: unknown): Autostart | Error {
    return (
        STATES.find((state) => state === value) ??
        new Error(`not an autostart state: ${JSON.stringify(value)}`)
    );
}

async function settle(call: Promise<unknown>): Promise<Autostart | Error> {
    try {
        return parseAutostart(await call);
    } catch (error: unknown) {
        return new Error(String(error));
    }
}

/** Whether Windows starts the app at sign-in, or why that is not known. */
export function readAutostart(): Promise<Autostart | Error> {
    return settle(invoke('get_autostart'));
}

/** Asks Windows to start the app at sign-in, or not; resolves to what Windows kept. */
export function setAutostart(on: boolean): Promise<Autostart | Error> {
    return settle(invoke('set_autostart', { on }));
}
