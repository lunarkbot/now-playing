/** The four bars of the app's mark, in the current text color. */
export function Bars({ size }: { size: number }) {
    return (
        <svg
            aria-hidden="true"
            width={size}
            height={size}
            viewBox="0 0 16 16"
            className="shrink-0"
        >
            <g fill="currentColor">
                <rect x="1" y="5" width="2" height="6" rx="1" />
                <rect x="5" y="2" width="2" height="12" rx="1" />
                <rect x="9" y="4" width="2" height="8" rx="1" />
                <rect x="13" y="1" width="2" height="14" rx="1" />
            </g>
        </svg>
    );
}

/** The app icon: lime bars on a dark rounded square, as `src-tauri/icons/icon.svg`. */
export function AppMark({ size }: { size: number }) {
    return (
        <svg
            role="img"
            aria-label="Now Playing Status"
            width={size}
            height={size}
            viewBox="0 0 100 100"
            className="shrink-0"
        >
            <rect width="100" height="100" rx="23" fill="#141414" />
            <g transform="translate(18 18) scale(4)" fill="#A3E635">
                <rect x="1" y="5" width="2" height="6" rx="1" />
                <rect x="5" y="2" width="2" height="12" rx="1" />
                <rect x="9" y="4" width="2" height="8" rx="1" />
                <rect x="13" y="1" width="2" height="14" rx="1" />
            </g>
        </svg>
    );
}
