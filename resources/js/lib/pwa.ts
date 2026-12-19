export type PwaAvailability = 'ready' | 'insecure_origin' | 'unsupported';

export interface PwaStatusInfo {
    availability: PwaAvailability;
    isStandalone: boolean;
    origin: string;
}

export function getPwaStatus(): PwaStatusInfo {
    if (typeof window === 'undefined') {
        return { availability: 'unsupported', isStandalone: false, origin: '' };
    }

    const isStandalone =
        window.matchMedia?.('(display-mode: standalone)').matches ||
        (window.navigator as Navigator & { standalone?: boolean }).standalone === true;

    if (!('serviceWorker' in navigator)) {
        return {
            availability: window.isSecureContext ? 'unsupported' : 'insecure_origin',
            isStandalone,
            origin: window.location.origin,
        };
    }

    if (!window.isSecureContext) {
        return {
            availability: 'insecure_origin',
            isStandalone,
            origin: window.location.origin,
        };
    }

    return {
        availability: 'ready',
        isStandalone,
        origin: window.location.origin,
    };
}

export async function registerServiceWorker(): Promise<ServiceWorkerRegistration | null> {
    if (typeof window === 'undefined' || import.meta.env.DEV) {
        return null;
    }

    const status = getPwaStatus();
    if (status.availability !== 'ready') {
        return null;
    }

    try {
        return await navigator.serviceWorker.register('/sw.js', { scope: '/' });
    } catch {
        return null;
    }
}

export async function clearOfflineStudyCaches(): Promise<void> {
    if (typeof window === 'undefined') {
        return;
    }

    try {
        if ('serviceWorker' in navigator && navigator.serviceWorker.controller) {
            navigator.serviceWorker.controller.postMessage({ type: 'CLEAR_USER_CACHES' });
        }
        if ('caches' in window) {
            const keys = await window.caches.keys();
            await Promise.all(
                keys.filter((key) => key.startsWith('gabayai-study-')).map((key) => window.caches.delete(key)),
            );
        }
    } catch {
        // Best-effort cleanup; ignore storage errors in restricted contexts.
    }
}
