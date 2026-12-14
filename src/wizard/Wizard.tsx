import { invoke } from '@tauri-apps/api/core';
import { useState } from 'react';

import type { BotProfile } from './bot.ts';
import { BotStep } from './BotStep.tsx';
import { BusinessStep } from './BusinessStep.tsx';
import { EmojiSetStep } from './EmojiSetStep.tsx';
import { EmojiStep } from './EmojiStep.tsx';
import { OwnerStep } from './OwnerStep.tsx';

function close() {
    invoke('close_window').catch((error: unknown) => {
        console.error('close_window failed:', error);
    });
}

/** The steps after Bot, which work with the bot found there. */
type Later = 'owner' | 'business' | 'emoji' | 'emojiSet';

/** The setup wizard. Finishing it, or skipping the emoji status, closes it: the engine
 * already runs once the owner is bound. */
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
                    onDone={() => {
                        setStep('emoji');
                    }}
                />
            );
        case 'emoji':
            return (
                <EmojiStep
                    onBack={() => {
                        setStep('business');
                    }}
                    onDone={() => {
                        setStep('emojiSet');
                    }}
                    onSkip={close}
                />
            );
        case 'emojiSet':
            return (
                <EmojiSetStep
                    onBack={() => {
                        setStep('emoji');
                    }}
                    onDone={close}
                />
            );
    }
}
