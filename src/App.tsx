import { useColorScheme } from './theme/useColorScheme.ts';
import { useWindowBackdrop } from './theme/useWindowBackdrop.ts';

/** The root view of the Now Playing Status window. */
export function App() {
    useWindowBackdrop(useColorScheme());

    return (
        <main className="p-6">
            <h1 className="text-lg font-semibold">Now Playing Status</h1>
            <p className="text-muted-foreground">
                Shows the music playing on this PC in your Telegram status.
            </p>
        </main>
    );
}
