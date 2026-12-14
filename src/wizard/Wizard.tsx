import { invoke } from '@tauri-apps/api/core';
import { useState } from 'react';

import type { BotProfile } from './bot.ts';
import { BotStep } from './BotStep.tsx';
import { BusinessStep } from './BusinessStep.tsx';
import { OwnerStep } from './OwnerStep.tsx';

function close() {
    invoke('close_window').catch((error: unknown) => {
        console.error('close_window failed:', error);
    });
}

/** The steps after Bot, which work with the bot found there. */
type Later = 'owner' | 'business';

/** The setup wizard. The steps after Business arrive with their checks; until then,
 * finishing the Business step closes the wizard. */
export function Wizard() {
    const [bot, setBot] = useState<BotProfile | null>(null);
    const [step, setStep] = useState<Later>('owner');

    if (bot === null) {
        return (
            <BotStep
                onDone={(found) => {
                    setBot(found);
                    setStep('owner');
                }}
            />
        );
    }
    switch (step) {
        case 'owner':
            return (
                <OwnerStep
                    bot={bot}
                    onBack={() => {
                        setBot(null);
                    }}
                    onDone={() => {
                        setStep('business');
                    }}
                />
            );
        case 'business':
            return (
                <BusinessStep
                    bot={bot}
                    onBack={() => {
                        setStep('owner');
                    }}
                    onDone={close}
                />
            );
    }
}
