import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { prepareStreamRequest } from '@/lib/csrf';

function stubDocument(options: { cookie?: string; metaCsrf?: string | null }): { setCookie: (next: string) => void } {
    let cookieValue = options.cookie ?? '';
    const metaContent = options.metaCsrf ?? null;

    vi.stubGlobal('document', {
        get cookie() {
            return cookieValue;
        },
        querySelector(selector: string) {
            if (selector === 'meta[name="csrf-token"]' && metaContent !== null) {
                return {
                    getAttribute(name: string) {
                        return name === 'content' ? metaContent : null;
                    },
                };
            }
            return null;
        },
    });

    return {
        setCookie(next: string) {
            cookieValue = next;
        },
    };
}

describe('prepareStreamRequest', () => {
    afterEach(() => {
        vi.unstubAllGlobals();
    });

    it('strips stale X-CSRF-TOKEN headers and injects live X-XSRF-TOKEN from the cookie', () => {
        stubDocument({
            cookie: 'gabay_session=abc; XSRF-TOKEN=live-xsrf-token%3D%3D',
            metaCsrf: 'stale-meta-token',
        });

        const controller = new AbortController();
        const prepared = prepareStreamRequest({
            method: 'POST',
            body: JSON.stringify({ selected_index: 1 }),
            signal: controller.signal,
            credentials: 'same-origin',
            headers: {
                'Content-Type': 'application/json',
                'X-STREAM-ID': 'stream-123',
                'X-CSRF-TOKEN': 'stale-meta-token',
            },
        });

        const headers = prepared.headers as Record<string, string>;
        expect(headers['X-CSRF-TOKEN']).toBeUndefined();
        expect(headers['x-csrf-token']).toBeUndefined();
        expect(headers['X-XSRF-TOKEN']).toBe('live-xsrf-token==');
        expect(headers['content-type']).toBe('application/json');
        expect(headers['x-stream-id']).toBe('stream-123');
        expect(headers['X-Requested-With']).toBe('XMLHttpRequest');
        expect(headers.Accept).toBe('application/json, text/markdown, text/plain');
        expect(prepared.method).toBe('POST');
        expect(prepared.body).toBe(JSON.stringify({ selected_index: 1 }));
        expect(prepared.signal).toBe(controller.signal);
        expect(prepared.credentials).toBe('same-origin');
    });

    it('preserves an explicit Accept header and re-reads rotated cookies on every send', () => {
        const doc = stubDocument({
            cookie: 'XSRF-TOKEN=token-v1',
            metaCsrf: 'stale-meta-token',
        });

        const first = prepareStreamRequest({
            method: 'POST',
            headers: {
                Accept: 'text/markdown',
                'X-Requested-With': 'CustomClient',
            },
        });
        const firstHeaders = first.headers as Record<string, string>;
        expect(firstHeaders['X-XSRF-TOKEN']).toBe('token-v1');
        expect(firstHeaders.accept).toBe('text/markdown');
        expect(firstHeaders['x-requested-with']).toBe('CustomClient');

        doc.setCookie('XSRF-TOKEN=token-v2');
        const second = prepareStreamRequest({
            method: 'POST',
            headers: {
                'x-csrf-token': 'stale-meta-token',
            },
        });
        const secondHeaders = second.headers as Record<string, string>;
        expect(secondHeaders['X-XSRF-TOKEN']).toBe('token-v2');
        expect(secondHeaders['x-csrf-token']).toBeUndefined();
        expect(secondHeaders['X-CSRF-TOKEN']).toBeUndefined();
    });

    it('falls back to the meta csrf-token only when XSRF-TOKEN cookie is absent', () => {
        stubDocument({
            cookie: 'gabay_session=abc',
            metaCsrf: 'fallback-meta-token',
        });

        const prepared = prepareStreamRequest({
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
        });

        const headers = prepared.headers as Record<string, string>;
        expect(headers['X-XSRF-TOKEN']).toBeUndefined();
        expect(headers['X-CSRF-TOKEN']).toBe('fallback-meta-token');
    });
});
