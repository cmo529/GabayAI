const ASSET_CACHE = 'gabayai-assets-v1';
const STUDY_HTML_CACHE = 'gabayai-study-html-v1';
const STUDY_INERTIA_CACHE = 'gabayai-study-inertia-v1';
const ALLOWED_CACHES = new Set([ASSET_CACHE, STUDY_HTML_CACHE, STUDY_INERTIA_CACHE]);

const PRECACHE_URLS = ['/manifest.webmanifest', '/favicon.svg?v=2', '/icons/icon-192.png'];

self.addEventListener('install', (event) => {
    event.waitUntil(
        caches
            .open(ASSET_CACHE)
            .then((cache) => cache.addAll(PRECACHE_URLS))
            .catch(() => undefined)
            .then(() => self.skipWaiting()),
    );
});

self.addEventListener('activate', (event) => {
    event.waitUntil(
        caches
            .keys()
            .then((keys) =>
                Promise.all(
                    keys.map((key) => {
                        if (!ALLOWED_CACHES.has(key)) {
                            return caches.delete(key);
                        }
                        return Promise.resolve(false);
                    }),
                ),
            )
            .then(() => self.clients.claim()),
    );
});

self.addEventListener('message', (event) => {
    if (event.data && event.data.type === 'CLEAR_USER_CACHES') {
        event.waitUntil(Promise.all([caches.delete(STUDY_HTML_CACHE), caches.delete(STUDY_INERTIA_CACHE)]));
    }
});

function isImmutableAsset(pathname) {
    return (
        pathname.startsWith('/build/assets/') ||
        pathname.startsWith('/icons/') ||
        pathname === '/favicon.ico' ||
        pathname === '/favicon.svg' ||
        pathname === '/apple-touch-icon.png' ||
        pathname === '/manifest.webmanifest'
    );
}

function isStudyRoute(pathname) {
    return (
        pathname === '/study/due' ||
        /^\/decks\/\d+$/.test(pathname) ||
        /^\/decks\/\d+\/study$/.test(pathname) ||
        /^\/decks\/\d+\/quiz$/.test(pathname)
    );
}

async function cacheFirst(request, cacheName) {
    const cache = await caches.open(cacheName);
    const cached = await cache.match(request);
    if (cached) {
        return cached;
    }
    const response = await fetch(request);
    if (response.ok) {
        cache.put(request, response.clone()).catch(() => undefined);
    }
    return response;
}

async function networkFirstStudy(request, cacheName) {
    const cache = await caches.open(cacheName);
    try {
        const response = await fetch(request);
        if (response.ok && response.type === 'basic') {
            cache.put(request, response.clone()).catch(() => undefined);
        }
        return response;
    } catch (error) {
        const cached = await cache.match(request);
        if (cached) {
            return cached;
        }
        throw error;
    }
}

self.addEventListener('fetch', (event) => {
    const { request } = event;
    if (request.method !== 'GET') {
        return;
    }

    const url = new URL(request.url);
    if (url.origin !== self.location.origin) {
        return;
    }

    if (isImmutableAsset(url.pathname)) {
        event.respondWith(cacheFirst(request, ASSET_CACHE));
        return;
    }

    if (isStudyRoute(url.pathname)) {
        const isInertia = request.headers.get('x-inertia') === 'true';
        const targetCache = isInertia ? STUDY_INERTIA_CACHE : STUDY_HTML_CACHE;
        event.respondWith(networkFirstStudy(request, targetCache));
    }
});
