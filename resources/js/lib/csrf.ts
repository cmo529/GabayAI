export function readXsrfToken(): string {
    if (typeof document === 'undefined') {
        return '';
    }
    const match = document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]+)/);
    return match ? decodeURIComponent(match[1]) : '';
}

export function readBroadcastCsrfHeaders(): Record<string, string> {
    const xsrfToken = readXsrfToken();
    if (xsrfToken) {
        return { 'X-XSRF-TOKEN': xsrfToken };
    }
    if (typeof document !== 'undefined') {
        const metaToken = document.querySelector('meta[name="csrf-token"]')?.getAttribute('content')?.trim() ?? '';
        if (metaToken) {
            return { 'X-CSRF-TOKEN': metaToken };
        }
    }
    return {};
}
