import { ACCESS_GRANTED, situationOf } from './access.ts';

const button = document.querySelector('#allow');
const status = document.querySelector('#status');
if (
    !(button instanceof HTMLButtonElement) ||
    !(status instanceof HTMLElement)
) {
    throw new Error('the page lacks its button or its status line');
}

const situation = situationOf(globalThis);

switch (situation.kind) {
    case 'outside':
        status.textContent =
            'Open this page from your bot in Telegram: tap “Allow emoji status” in the chat with it.';
        break;
    case 'outdated':
        situation.app.ready();
        status.textContent =
            'This version of Telegram cannot grant emoji status access. Update Telegram and open the page again.';
        break;
    case 'ready': {
        const { app } = situation;
        app.ready();
        button.disabled = false;
        button.addEventListener('click', () => {
            button.disabled = true;
            status.textContent = 'Answer Telegram to continue.';
            app.requestEmojiStatusAccess((allowed) => {
                if (allowed) {
                    status.textContent =
                        'Allowed. Your bot passes it on to Now Playing Status.';
                    // Closes the page and reaches the bot as a message from the owner.
                    app.sendData(ACCESS_GRANTED);
                } else {
                    button.disabled = false;
                    status.textContent =
                        'Not allowed: the app sets your bio only. Tap the button to be asked again.';
                }
            });
        });
        break;
    }
}
