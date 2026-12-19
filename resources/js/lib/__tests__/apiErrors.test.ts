import { describe, expect, it } from 'vite-plus/test';

import { classifyApiError, extractResponseErrorMessage, parseUnknownErrorMessage } from '@/lib/apiErrors';

const LARAVEL_419_HTML =
    '<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>419 Page Expired</title><style>body{margin:0}.laravel-error, .laravel-error * { box-sizing: border-box; }</style></head><body><div class="laravel-error">419 Page Expired</div></body></html>';

describe('apiErrors', () => {
    it('never leaks raw 419 HTML documents from Errors or strings', () => {
        const fromError = parseUnknownErrorMessage(new Error(LARAVEL_419_HTML), 'Could not load AI explanation.');
        const fromString = parseUnknownErrorMessage(LARAVEL_419_HTML, 'Could not load AI explanation.');

        for (const message of [fromError, fromString]) {
            expect(message).toBe('Your session expired (HTTP 419). Please refresh the page and try again.');
            expect(message).not.toContain('<');
            expect(message).not.toContain('box-sizing');
        }
    });

    it('summarizes non-419 HTML error pages and untitled HTML without leaking markup', () => {
        const badGatewayHtml =
            '<!DOCTYPE html><html><head><title>502 Bad Gateway</title></head><body>Oops</body></html>';
        const untitledHtml = '<div><p>Internal failure</p></div>';

        const badGateway = parseUnknownErrorMessage(new Error(badGatewayHtml), 'Could not load AI explanation.');
        expect(badGateway).toBe('Could not load AI explanation. (502 Bad Gateway)');
        expect(badGateway).not.toContain('<');

        const untitled = parseUnknownErrorMessage(untitledHtml, 'Could not load AI explanation.');
        expect(untitled).toBe('Could not load AI explanation.');
        expect(untitled).not.toContain('<');
    });

    it('extracts structured JSON messages from Errors and responses', async () => {
        expect(parseUnknownErrorMessage(new Error(JSON.stringify({ message: 'Model overloaded' })), 'Fallback')).toBe(
            'Model overloaded',
        );
        expect(parseUnknownErrorMessage(JSON.stringify({ error: 'Upstream timeout' }), 'Fallback')).toBe(
            'Upstream timeout',
        );
        expect(
            parseUnknownErrorMessage(
                new Error(JSON.stringify({ errors: { selected_index: ['Please select an option.'] } })),
                'Fallback',
            ),
        ).toBe('Please select an option.');

        const html419Response = new Response(LARAVEL_419_HTML, {
            status: 419,
            headers: { 'Content-Type': 'text/html; charset=utf-8' },
        });
        expect(await extractResponseErrorMessage(html419Response, 'Could not load AI explanation.')).toBe(
            'Your session expired (HTTP 419). Please refresh the page and try again.',
        );

        const json422Response = new Response(
            JSON.stringify({
                errors: { selected_index: ['Please select an option before requesting an explanation.'] },
            }),
            {
                status: 422,
                headers: { 'Content-Type': 'application/json' },
            },
        );
        expect(await extractResponseErrorMessage(json422Response, 'Could not load AI explanation.')).toBe(
            'Please select an option before requesting an explanation.',
        );
    });

    it('classifies 419 and CSRF mismatch errors as session expired warnings without HTML', () => {
        for (const input of [
            LARAVEL_419_HTML,
            'CSRF token mismatch.',
            'Your session expired (HTTP 419). Please refresh the page and try again.',
        ]) {
            const classified = classifyApiError(input, 'AI explanation failed');
            expect(classified).toEqual({
                title: 'Session expired',
                description: 'Your session expired. Please refresh the page and try again.',
                variant: 'warning',
            });
            expect(classified.description).not.toContain('<');
        }
    });
});
