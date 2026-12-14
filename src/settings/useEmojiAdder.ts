import { useRef, useState } from 'react';

import { sentence } from '@/lib/sentence.ts';

import { type EmojiPack, findEmojiPack, isEmojiId } from './emojiPack.ts';
import { addEmoji } from './useSettings.ts';

/** The "Add by ID or pack link" field: an id joins the set, a pack link opens the pack. */
export function useEmojiAdder() {
    const [draft, setDraft] = useState('');
    const [refusal, setRefusal] = useState<string | null>(null);
    const [pack, setPack] = useState<EmojiPack | null>(null);
    // A pack is asked of Telegram, which may take seconds.
    const [busy, setBusy] = useState(false);
    // Counts edits and adds: an answer is shown only while nothing came after its add.
    const latest = useRef(0);

    const edit = (text: string) => {
        latest.current += 1;
        setDraft(text);
        setRefusal(null);
        setBusy(false);
    };

    const add = () => {
        const sent = draft;
        if (sent.trim() === '' || busy) {
            return;
        }
        latest.current += 1;
        const request = latest.current;
        setRefusal(null);
        setBusy(true);
        const answered = (refused: string | null) => {
            setBusy(false);
            setRefusal(refused === null ? null : sentence(refused));
            if (refused === null) {
                setDraft('');
            }
        };
        if (isEmojiId(sent)) {
            void addEmoji(sent).then((refused) => {
                if (latest.current === request) {
                    answered(refused);
                }
            });
            return;
        }
        void findEmojiPack(sent).then((found) => {
            if (latest.current !== request) {
                return;
            }
            if (typeof found === 'string') {
                answered(found);
            } else {
                answered(null);
                setPack(found);
            }
        });
    };

    const closePack = () => {
        setPack(null);
    };

    return { draft, refusal, pack, busy, edit, add, closePack };
}
