export interface ClassifiedApiError {
    title: string;
    description: string;
    variant: 'warning' | 'destructive';
}

function truncateDescription(text: string, maxLen = 260): string {
    const trimmed = text.trim();
    if (trimmed.length <= maxLen) return trimmed;
    return `${trimmed.slice(0, maxLen - 1).trimEnd()}…`;
}

export async function extractResponseErrorMessage(response: Response, fallback: string): Promise<string> {
    const statusFallback = `${fallback} (HTTP ${response.status})`;
    const contentType = response.headers.get('content-type') ?? '';

    try {
        if (contentType.includes('application/json')) {
            const payload = (await response.json()) as {
                message?: unknown;
                error?: unknown;
                errors?: Record<string, string[] | string>;
            };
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
            return statusFallback;
        }

        const text = (await response.text()).trim();
        if (text.startsWith('{')) {
            try {
                const payload = JSON.parse(text) as { message?: unknown; error?: unknown };
                if (typeof payload.message === 'string' && payload.message.trim().length > 0) {
                    return payload.message.trim();
                }
                if (typeof payload.error === 'string' && payload.error.trim().length > 0) {
                    return payload.error.trim();
                }
            } catch {
                // Fall through to plain text check.
            }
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
        const trimmed = err.trim();
        return trimmed || fallback;
    }

    if (err instanceof Error) {
        const raw = err.message.trim();
        if (raw.startsWith('{')) {
            try {
                const parsed = JSON.parse(raw) as { message?: unknown; error?: unknown };
                if (typeof parsed.message === 'string' && parsed.message.trim().length > 0) {
                    return parsed.message.trim();
                }
                if (typeof parsed.error === 'string' && parsed.error.trim().length > 0) {
                    return parsed.error.trim();
                }
            } catch {
                // Fall back to raw message.
            }
        }
        return raw || fallback;
    }

    return fallback;
}

export function classifyApiError(rawMessage: string, fallbackTitle = 'API request failed'): ClassifiedApiError {
    const cleaned = rawMessage.trim() || 'An unexpected API error occurred. Please try again.';
    const lower = cleaned.toLowerCase();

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
