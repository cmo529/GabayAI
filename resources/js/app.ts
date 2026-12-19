import '../css/app.css';

import { createInertiaApp, router, socketId } from '@inertiajs/vue3';
import { echo as liveEcho } from '@inertiajs/vue3/echo';
import { configureEcho, echo } from '@laravel/echo-vue';
import { ConfigProvider } from 'reka-ui';
import type { DefineComponent } from 'vue';
import { createApp, h } from 'vue';

import AppLayout from './layouts/AppLayout.vue';
import { readBroadcastCsrfHeaders } from './lib/csrf';
import { registerServiceWorker } from './lib/pwa';

const configuredReverbHost = import.meta.env.VITE_REVERB_HOST?.trim();
const browserHostname = typeof window !== 'undefined' ? window.location.hostname : undefined;
const reverbHost =
    configuredReverbHost && configuredReverbHost !== 'auto' ? configuredReverbHost : browserHostname || 'localhost';

configureEcho({
    broadcaster: 'reverb',
    wsHost: reverbHost,
    namespace: false,
    channelAuthorization: {
        transport: 'ajax',
        endpoint: '/broadcasting/auth',
        headersProvider: () => ({
            'X-Requested-With': 'XMLHttpRequest',
            ...readBroadcastCsrfHeaders(),
        }),
    },
});

socketId.resolveUsing(() => echo().socketId());

const pages = import.meta.glob<DefineComponent>('./pages/**/*.vue');

void createInertiaApp({
    title: (title) => (title ? `${title} — GabayAI` : 'GabayAI'),
    resolve: async (name) => {
        const loader = pages[`./pages/${name}.vue`];
        if (!loader) {
            throw new Error(`Inertia page not found: ./pages/${name}.vue`);
        }
        return await loader();
    },
    setup({ el, App, props, plugin }) {
        createApp({
            render: () => h(ConfigProvider, { scrollBody: false }, { default: () => h(App, props) }),
        })
            .use(plugin)
            .mount(el);
    },
    live: liveEcho(),
    layout: (name) => {
        if (name === 'Error' || name.startsWith('Auth/') || name === 'Decks/Print') {
            return null;
        }
        if (name === 'Study/Show' || name === 'Quiz/Show') {
            return [AppLayout, { immersive: true }];
        }
        return AppLayout;
    },
    progress: {
        delay: 150,
        color: 'var(--primary)',
        showSpinner: false,
    },
});

if (import.meta.env.DEV && typeof document !== 'undefined') {
    document.addEventListener('laravel:restarted', (event) => {
        event.preventDefault();
        router.reload();
    });
}

void registerServiceWorker();
