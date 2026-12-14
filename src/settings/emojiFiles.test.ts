import { afterEach, describe, expect, it, vi } from 'vitest';

import { loadAnimation } from './emojiFiles.ts';

vi.mock('@tauri-apps/api/core', () => ({
    convertFileSrc: (path: string, protocol: string) =>
        `http://${protocol}.localhost/${encodeURIComponent(path)}`,
}));

function answer(status: number, type: string | null, body: string): void {
    const headers: Record<string, string> =
        type === null ? {} : { 'Content-Type': type };
    vi.stubGlobal(
        'fetch',
        vi.fn(() => Promise.resolve(new Response(body, { status, headers }))),
    );
}

describe('loadAnimation', () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it('asks for the animation by its own address', async () => {
        answer(404, null, '');
        await loadAnimation('5368324170671202286');
        expect(fetch).toHaveBeenCalledWith(
            'http://emoji.localhost/5368324170671202286.animation',
        );
    });

    it('plays a WebM from memory', async () => {
        answer(200, 'video/webm', 'webm');
        const animation = await loadAnimation('1');
        expect(animation?.kind).toBe('video');
        if (animation?.kind === 'video') {
            expect(await animation.video.text()).toBe('webm');
        }
    });

    it('reads a Lottie animation', async () => {
        answer(200, 'application/json', '{"v":"5.5.2","layers":[]}');
        expect(await loadAnimation('1')).toEqual({
            kind: 'lottie',
            data: { v: '5.5.2', layers: [] },
        });
    });

    it('has none for an emoji that does not move, or anything else', async () => {
        answer(404, null, '');
        expect(await loadAnimation('1')).toBeNull();
        answer(200, 'application/json', '[1, 2]');
        expect(await loadAnimation('1')).toBeNull();
        answer(200, 'application/json', '{"ok":false}');
        expect(await loadAnimation('1')).toBeNull();
        answer(200, 'image/webp', 'RIFF');
        expect(await loadAnimation('1')).toBeNull();
    });
});
