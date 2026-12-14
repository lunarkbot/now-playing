import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App.tsx';
import './index.css';

const root = document.getElementById('root');
if (root === null) {
    throw new Error(
        'index.html has no element with id "root" to mount the app into.',
    );
}

// The browser's own menu is out of place in an app window; a text field keeps it for Paste.
document.addEventListener('contextmenu', (event) => {
    const { target } = event;
    const inField =
        target instanceof Element && target.closest('input, textarea') !== null;
    if (!inField) {
        event.preventDefault();
    }
});

createRoot(root).render(
    <StrictMode>
        <App />
    </StrictMode>,
);
