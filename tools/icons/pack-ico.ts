/**
 * Packs PNG frames into one `.ico` file, each frame stored as PNG:
 * `node tools/icons/pack-ico.ts <out.ico> <frame.png>…`. Run by `just tray-icons`.
 */
import { readFileSync, writeFileSync } from 'node:fs';

const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const HEADER_SIZE = 6;
const ENTRY_SIZE = 16;

/**
 * The width and height of a PNG image, read from its IHDR chunk.
 *
 * @throws If the bytes are not a PNG image.
 */
function pngSize(
    png: Uint8Array,
    name: string,
): { width: number; height: number } {
    const isPng =
        png.length >= 24 &&
        PNG_SIGNATURE.every((byte, index) => png[index] === byte);
    if (!isPng) {
        throw new Error(`${name} is not a PNG image.`);
    }
    const view = new DataView(png.buffer, png.byteOffset, png.byteLength);
    return { width: view.getUint32(16), height: view.getUint32(20) };
}

/**
 * An `.ico` file holding the given PNG frames.
 *
 * @throws If a frame is not a PNG image or is larger than 256 px.
 */
function packIco(
    frames: readonly { name: string; png: Uint8Array }[],
): Uint8Array {
    const dataSize = frames.reduce((sum, frame) => sum + frame.png.length, 0);
    const ico = new Uint8Array(
        HEADER_SIZE + ENTRY_SIZE * frames.length + dataSize,
    );
    const view = new DataView(ico.buffer);
    view.setUint16(2, 1, true); // type: icon
    view.setUint16(4, frames.length, true);

    let offset = HEADER_SIZE + ENTRY_SIZE * frames.length;
    frames.forEach(({ name, png }, index) => {
        const { width, height } = pngSize(png, name);
        if (width > 256 || height > 256) {
            throw new Error(
                `${name} is larger than the 256 px an icon frame allows.`,
            );
        }
        const entry = HEADER_SIZE + ENTRY_SIZE * index;
        // A size byte of 0 means 256.
        view.setUint8(entry, width % 256);
        view.setUint8(entry + 1, height % 256);
        view.setUint16(entry + 4, 1, true); // color planes
        view.setUint16(entry + 6, 32, true); // bits per pixel
        view.setUint32(entry + 8, png.length, true);
        view.setUint32(entry + 12, offset, true);
        ico.set(png, offset);
        offset += png.length;
    });
    return ico;
}

const [output, ...inputs] = process.argv.slice(2);
if (output === undefined || inputs.length === 0) {
    throw new Error(
        'Usage: node tools/icons/pack-ico.ts <out.ico> <frame.png>…',
    );
}
writeFileSync(
    output,
    packIco(inputs.map((name) => ({ name, png: readFileSync(name) }))),
);
