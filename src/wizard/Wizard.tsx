import { invoke } from '@tauri-apps/api/core';

import { BotStep } from './BotStep.tsx';

/** The setup wizard. The steps after Bot arrive with their checks; until then, finishing
 * the Bot step closes the wizard. */
export function Wizard() {
    return (
        <BotStep
            onDone={() => {
                invoke('close_window').catch((error: unknown) => {
                    console.error('close_window failed:', error);
                });
            }}
        />
    );
}
