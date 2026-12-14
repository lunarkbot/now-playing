import { getCurrentWindow } from '@tauri-apps/api/window';

import { Flyout } from './flyout/Flyout.tsx';
import type { Settings } from './settings/settings.ts';
import { SettingsWindow } from './settings/SettingsWindow.tsx';
import { useSettings } from './settings/useSettings.ts';
import { useColorScheme } from './theme/useColorScheme.ts';
import { useWindowBackdrop } from './theme/useWindowBackdrop.ts';
import { Wizard } from './wizard/Wizard.tsx';

/** The label of the window this page runs in, as `flyout.rs` and `app_windows.rs` name them. */
const WINDOW = getCurrentWindow().label;

/** The root view: waits for the settings, which hold the theme, before drawing anything. */
export function App() {
    const settings = useSettings();
    return settings === undefined ? null : <Window settings={settings} />;
}

function Window({ settings }: { settings: Settings }) {
    useWindowBackdrop(useColorScheme(settings.theme));
    switch (WINDOW) {
        case 'flyout':
            return <Flyout />;
        case 'wizard':
            return <Wizard />;
        default:
            return <SettingsWindow settings={settings} />;
    }
}
