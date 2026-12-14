import { invoke } from '@tauri-apps/api/core';
import { useState } from 'react';

import type { BotProfile } from './bot.ts';
import { BotStep } from './BotStep.tsx';
import { OwnerStep } from './OwnerStep.tsx';

function close() {
    invoke('close_window').catch((error: unknown) => {
        console.error('close_window failed:', error);
    });
}

/** The setup wizard. The steps after Owner arrive with their checks; until then, finishing
 * the Owner step closes the wizard. */
export function Wizard() {
    // The bot found in the Bot step; the steps after it work with that bot.
    const [bot, setBot] = useState<BotProfile | null>(null);

    return bot === null ? (
        <BotStep onDone={setBot} />
    ) : (
        <OwnerStep
            bot={bot}
            onBack={() => {
                setBot(null);
            }}
            onDone={close}
        />
    );
}
