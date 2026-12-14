import { invoke } from '@tauri-apps/api/core';

/** A page the About tab opens in the browser, by the name `commands/about.rs` knows it. */
export type Link = 'source' | 'privacy' | 'impressum';

/** Opens `link` in the browser; resolves to whether Windows started it. */
export async function openLink(link: Link): Promise<boolean> {
    try {
        await invoke('open_link', { link });
        return true;
    } catch (error: unknown) {
        console.error('open_link failed:', error);
        return false;
    }
}

/** One shipped package and its license texts, by index into {@link Notices.texts}. */
export interface NoticePackage {
    readonly name: string;
    readonly version: string | null;
    readonly license: string;
    readonly texts: readonly number[];
}

/** The third-party license texts `just licenses` collects. */
export interface Notices {
    readonly packages: readonly NoticePackage[];
    readonly texts: readonly string[];
}

/** Loads the license texts, kept out of the window's first load for their size. */
export async function loadNotices(): Promise<Notices> {
    const notices = await import('./notices/third-party.json');
    return notices.default;
}
