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

export function prepareStreamRequest(request: RequestInit): RequestInit {
    const normalized = new Headers(request.headers);
    normalized.delete('x-csrf-token');
    normalized.delete('x-xsrf-token');

    const headers: Record<string, string> = {};
    normalized.forEach((value, key) => {
        headers[key] = value;
    });

    Object.assign(headers, readBroadcastCsrfHeaders());

    if (!normalized.has('x-requested-with')) {
        headers['X-Requested-With'] = 'XMLHttpRequest';
    }

    if (!normalized.has('accept')) {
        headers.Accept = 'application/json, text/markdown, text/plain';
    }

    return {
        ...request,
        headers,
    };
}
