import { readdir, readFile } from 'node:fs/promises';
import { extname, join } from 'node:path';

/** One source file, by its repository-relative `/`-separated path. */
export interface SourceFile {
    readonly path: string;
    readonly text: string;
}

/** Directories never entered, by repository-relative path: dependencies, build output, generated files, editor state. */
const SKIPPED_DIRECTORIES: ReadonlySet<string> = new Set([
    '.git',
    '.idea',
    '.vscode',
    'coverage',
    'dist',
    'mini-app/dist',
    'node_modules',
    'src/settings/notices',
    'src-tauri/gen',
    'src-tauri/icons',
    'src-tauri/target',
]);

/** Extensions of the files a check may read. */
const SOURCE_EXTENSIONS: ReadonlySet<string> = new Set([
    '.rs',
    '.ts',
    '.tsx',
    '.json',
    '.json5',
    '.toml',
    '.html',
    '.css',
    '.xml',
]);

/**
 * Reads every source file of the repository, line endings normalized to `\n`.
 *
 * @throws If a directory cannot be read. A walk that silently skipped part of the
 * tree would pass every check for the part it never saw.
 */
export async function readRepository(root: string): Promise<SourceFile[]> {
    const walk = async (directory: string): Promise<string[]> => {
        const entries = await readdir(join(root, directory), {
            withFileTypes: true,
        });
        const nested = await Promise.all(
            entries.map(async (entry) => {
                const path =
                    directory === ''
                        ? entry.name
                        : `${directory}/${entry.name}`;
                if (entry.isDirectory()) {
                    return SKIPPED_DIRECTORIES.has(path) ? [] : walk(path);
                }
                return entry.isFile() &&
                    SOURCE_EXTENSIONS.has(extname(entry.name))
                    ? [path]
                    : [];
            }),
        );
        return nested.flat();
    };

    const paths = await walk('');
    const files = await Promise.all(
        paths.map(async (path) => ({
            path,
            text: (await readFile(join(root, path), 'utf8')).replace(
                /\r\n/g,
                '\n',
            ),
        })),
    );
    return files.sort((a, b) => a.path.localeCompare(b.path));
}
