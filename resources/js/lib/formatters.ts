export function formatDateTime(iso: string | null | undefined): string {
    if (!iso) return 'Never';
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
}

export function formatShortDate(iso: string | null | undefined): string {
    if (!iso) return '—';
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleDateString(undefined, { dateStyle: 'medium' });
}

export function formatRelativeTime(iso: string | null | undefined): string {
    if (!iso) return 'Never';
    const date = new Date(iso);
    const ms = date.getTime();
    if (Number.isNaN(ms)) return iso;

    const diffSeconds = Math.round((Date.now() - ms) / 1000);
    if (diffSeconds < 0) {
        return 'Just now';
    }
    if (diffSeconds < 45) {
        return 'Just now';
    }
    const diffMinutes = Math.floor(diffSeconds / 60);
    if (diffMinutes < 60) {
        return `${diffMinutes}m ago`;
    }
    const diffHours = Math.floor(diffMinutes / 60);
    if (diffHours < 24) {
        return `${diffHours}h ago`;
    }
    const diffDays = Math.floor(diffHours / 24);
    if (diffDays < 30) {
        return `${diffDays}d ago`;
    }
    return formatShortDate(iso);
}

export function summarizeUserAgent(ua: string | null | undefined): string {
    if (!ua || !ua.trim()) return 'Unknown client';
    const raw = ua.trim();

    let browser = 'Browser';
    if (raw.includes('Edg/')) browser = 'Edge';
    else if (raw.includes('OPR/') || raw.includes('Opera')) browser = 'Opera';
    else if (raw.includes('Firefox/')) browser = 'Firefox';
    else if (raw.includes('Chrome/') && !raw.includes('Chromium')) browser = 'Chrome';
    else if (raw.includes('Safari/') && !raw.includes('Chrome')) browser = 'Safari';
    else if (raw.includes('curl/')) browser = 'curl';

    let os = '';
    if (raw.includes('Windows')) os = 'Windows';
    else if (raw.includes('iPhone') || raw.includes('iPad')) os = 'iOS';
    else if (raw.includes('Android')) os = 'Android';
    else if (raw.includes('Mac OS X') || raw.includes('Macintosh')) os = 'macOS';
    else if (raw.includes('Linux')) os = 'Linux';

    if (browser === 'Browser' && !os) {
        return raw.length > 36 ? `${raw.slice(0, 36)}…` : raw;
    }

    return os ? `${browser} on ${os}` : browser;
}
