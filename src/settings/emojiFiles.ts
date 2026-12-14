import { convertFileSrc } from '@tauri-apps/api/core';

import { isRecord } from '@/lib/parse.ts';

/** The protocol Rust serves emoji on: `SCHEME` in `src-tauri/src/emoji_pictures.rs`. */
const SCHEME = 'emoji';

/** Where the still picture of emoji `id` loads from. */
export function pictureUrl(id: string): string {
    return convertFileSrc(id, SCHEME);
}

/** How emoji `id` moves: a video to play, or the Lottie animation a TGS holds. */
export type EmojiAnimation =
    | { readonly kind: 'video'; readonly url: string }
    | { readonly kind: 'lottie'; readonly data: Record<string, unknown> };

/** The animation of emoji `id`; `null` for one that does not move or cannot be had. */
export async function loadAnimation(
    id: string,
): Promise<EmojiAnimation | null> {
    // `ANIMATION` in emoji_pictures.rs; a `/` would be escaped into the id.
    const url = convertFileSrc(`${id}.animation`, SCHEME);
    try {
        const response = await fetch(url);
        if (!response.ok) {
            return null;
        }
        switch (response.headers.get('Content-Type')) {
            case 'video/webm':
                // The video element loads it again by its address.
                void response.body?.cancel();
                return { kind: 'video', url };
            case 'application/json': {
                const data: unknown = await response.json();
                return isRecord(data) ? { kind: 'lottie', data } : null;
            }
            default:
                return null;
        }
    } catch (error: unknown) {
        console.error(`Could not load the animation of emoji ${id}:`, error);
        return null;
    }
}
