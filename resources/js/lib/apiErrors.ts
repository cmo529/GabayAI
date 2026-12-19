export interface ClassifiedApiError {
    title: string;
    description: string;
    variant: 'warning' | 'destructive';
}

const SESSION_EXPIRED_MESSAGE = 'Your session expired (HTTP 419). Please refresh the page and try again.';

interface StructuredErrorPayload {
    message?: unknown;
    error?: unknown;
    errors?: Record<string, string[] | string>;
}

function truncateDescription(text: string, maxLen = 260): string {
    const trimmed = text.trim();
    if (trimmed.length <= maxLen) return trimmed;
    return `${trimmed.slice(0, maxLen - 1).trimEnd()}…`;
}

function extractPayloadMessage(payload: StructuredErrorPayload): string | null {
    const firstFieldError = payload.errors
        ? Object.values(payload.errors)
              .flat()
              .find((msg): msg is string => typeof msg === 'string' && msg.trim().length > 0)
        : undefined;
    if (firstFieldError) return firstFieldError.trim();
    if (typeof payload.message === 'string' && payload.message.trim().length > 0) {
        return payload.message.trim();
    }
    if (typeof payload.error === 'string' && payload.error.trim().length > 0) {
        return payload.error.trim();
    }
    return null;
}

function isHtmlDocument(text: string): boolean {
    if (/^<(?:!doctype|html|head|body|title|meta|style|script|div|section|main|\?xml)\b/i.test(text)) {
        return true;
    }
    return text.startsWith('<') && /<\/[a-z][\w-]*>/i.test(text);
}

function decodeBasicHtmlEntities(text: string): string {
    return text
        .replace(/&amp;/gi, '&')
        .replace(/&lt;/gi, '<')
        .replace(/&gt;/gi, '>')
        .replace(/&quot;/gi, '"')
        .replace(/&#39;|&#x27;/gi, "'")
        .replace(/&nbsp;/gi, ' ');
}

function extractHtmlErrorSummary(html: string, fallback: string): string {
    const titleMatch = html.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
    const rawTitle = titleMatch ? titleMatch[1].replace(/<[^>]*>/g, '') : '';
    const title = decodeBasicHtmlEntities(rawTitle).replace(/\s+/g, ' ').trim();

    if (/\b419\b|page expired|csrf token mismatch/i.test(title) || /<title[^>]*>[^<]*419/i.test(html)) {
        return SESSION_EXPIRED_MESSAGE;
    }

    if (title.length > 0) {
        return `${fallback} (${truncateDescription(title, 120)})`;
    }

    return fallback;
}

function sanitizeErrorText(raw: string, fallback: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return fallback;

    if (trimmed.startsWith('{')) {
        try {
            const parsed = JSON.parse(trimmed) as StructuredErrorPayload;
            const extracted = extractPayloadMessage(parsed);
            if (extracted) {
                return /csrf token mismatch|page expired/i.test(extracted) ? SESSION_EXPIRED_MESSAGE : extracted;
            }
            return fallback;
        } catch {
            // Fall through to HTML and plain text checks.
        }
    }

    if (isHtmlDocument(trimmed)) {
        return extractHtmlErrorSummary(trimmed, fallback);
    }

    if (/csrf token mismatch|page expired/i.test(trimmed)) {
        return SESSION_EXPIRED_MESSAGE;
    }

    return trimmed;
}

export async function extractResponseErrorMessage(response: Response, fallback: string): Promise<string> {
    const statusFallback = `${fallback} (HTTP ${response.status})`;
    const contentType = response.headers.get('content-type') ?? '';

    try {
        if (contentType.includes('application/json')) {
            const payload = (await response.json()) as StructuredErrorPayload;
            const message = extractPayloadMessage(payload);
            if (response.status === 419 && (!message || /csrf token mismatch|page expired/i.test(message))) {
                return SESSION_EXPIRED_MESSAGE;
            }
            if (message) {
                return message;
            }
            return statusFallback;
        }

        const text = (await response.text()).trim();
        if (text.startsWith('{')) {
            try {
                const payload = JSON.parse(text) as StructuredErrorPayload;
                const message = extractPayloadMessage(payload);
                if (response.status === 419 && (!message || /csrf token mismatch|page expired/i.test(message))) {
                    return SESSION_EXPIRED_MESSAGE;
                }
                if (message) {
                    return message;
                }
            } catch {
                // Fall through to status / HTML check.
            }
        }
        if (response.status === 419) {
            return SESSION_EXPIRED_MESSAGE;
        }
        if (isHtmlDocument(text)) {
            return extractHtmlErrorSummary(text, statusFallback);
        }
        if (text.length > 0 && !text.startsWith('<')) {
            return truncateDescription(text);
        }
    } catch {
        // Ignore body parse failure and use HTTP status fallback.
    }

    return statusFallback;
}

export function parseUnknownErrorMessage(err: unknown, fallback: string): string {
    if (typeof err === 'string') {
        return sanitizeErrorText(err, fallback);
    }

    if (err instanceof Error) {
        return sanitizeErrorText(err.message, fallback);
    }

    return fallback;
}

export function classifyApiError(rawMessage: string, fallbackTitle = 'API request failed'): ClassifiedApiError {
    const cleaned = sanitizeErrorText(rawMessage, 'An unexpected API error occurred. Please try again.');
    const lower = cleaned.toLowerCase();

    if (
        lower.includes('http 419') ||
        lower.includes('419 page expired') ||
        lower.includes('page expired') ||
        lower.includes('csrf token mismatch') ||
        lower.includes('session expired')
    ) {
        return {
            title: 'Session expired',
            description: 'Your session expired. Please refresh the page and try again.',
            variant: 'warning',
        };
    }

    if (
        lower.includes('high demand') ||
        lower.includes('overloaded') ||
        lower.includes('unavailable') ||
        lower.includes('http 503') ||
        lower.includes('status 503')
    ) {
        return {
            title: 'Model experiencing high demand',
            description: truncateDescription(cleaned),
            variant: 'warning',
        };
    }

    if (
        lower.includes('rate limit') ||
        lower.includes('quota') ||
        lower.includes('resource_exhausted') ||
        lower.includes('http 429') ||
        lower.includes('too many requests')
    ) {
        return {
            title: 'API rate limit reached',
            description: truncateDescription(cleaned),
            variant: 'warning',
        };
    }

    if (lower.includes('timed out') || lower.includes('timeout') || lower.includes('http 504')) {
        return {
            title: 'AI request timed out',
            description: truncateDescription(cleaned),
            variant: 'warning',
        };
    }

    if (
        lower.includes('api key') ||
        lower.includes('unauthenticated') ||
        lower.includes('permission_denied') ||
        lower.includes('http 401') ||
        lower.includes('http 403')
    ) {
        return {
            title: 'Invalid or missing API key',
            description: truncateDescription(cleaned),
            variant: 'destructive',
        };
    }

    if (
        lower.includes('not found') ||
        lower.includes('not installed') ||
        lower.includes('not available') ||
        lower.includes('http 404')
    ) {
        return {
            title: 'Model not available',
            description: truncateDescription(cleaned),
            variant: 'destructive',
        };
    }

    if (
        lower.includes('cannot reach') ||
        lower.includes('unreachable') ||
        lower.includes('failed to fetch') ||
        lower.includes('networkerror') ||
        lower.includes('network error') ||
        lower.includes('offline')
    ) {
        return {
            title: 'Unable to reach AI provider',
            description: truncateDescription(cleaned),
            variant: 'destructive',
        };
    }

    return {
        title: fallbackTitle,
        description: truncateDescription(cleaned),
        variant: 'destructive',
    };
}
