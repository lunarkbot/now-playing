import { getCurrentWindow } from '@tauri-apps/api/window';

import { Flyout } from './flyout/Flyout.tsx';
import { useColorScheme } from './theme/useColorScheme.ts';
import { useWindowBackdrop } from './theme/useWindowBackdrop.ts';

/** The label of the window this page runs in: `src-tauri/src/flyout.rs` names the flyout. */
const WINDOW = getCurrentWindow().label;

/** The root view: the flyout in its window, the placeholder main window elsewhere. */
export function App() {
    useWindowBackdrop(useColorScheme());

    if (WINDOW === 'flyout') {
        return <Flyout />;
    }
    return (
        <main className="p-6">
            <h1 className="text-lg font-semibold">Now Playing Status</h1>
            <p className="text-muted-foreground">
                Shows the music playing on this PC in your Telegram status.
            </p>
        </main>
    );
}
