import type { ShownTrack } from './snapshot.ts';

/** What the copy button puts on the clipboard: `Artist — Title`, or the title alone, as in the bio but without its prefix. */
export function copyText(track: ShownTrack): string {
    const title = track.title.trim();
    const artist = track.artist.trim();
    return artist === '' ? title : `${artist} — ${title}`;
}
