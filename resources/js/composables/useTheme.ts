import { computed, onBeforeUnmount, onMounted, ref } from 'vue';

export type Theme = 'light' | 'dark';
export type ThemeMode = 'dark' | 'light' | 'system';
export type ColorThemeId = 'prism' | 'botanical' | 'compass' | 'orchid' | 'clay' | 'lagoon';

export interface ThemePreviewSwatches {
    bg: string;
    card: string;
    border: string;
    primary: string;
    spark: string;
    success: string;
}

export interface ColorThemeOption {
    id: ColorThemeId;
    name: string;
    tagline: string;
    dark: ThemePreviewSwatches;
    light: ThemePreviewSwatches;
}

export const COLOR_THEMES: ColorThemeOption[] = [
    {
        id: 'prism',
        name: 'Prism',
        tagline: 'Cobalt indigo & warm amber on graphite',
        dark: {
            bg: '#16181f',
            card: '#1f222c',
            border: '#353a49',
            primary: '#667eea',
            spark: '#f5b041',
            success: '#4cd695',
        },
        light: {
            bg: '#f5f6fa',
            card: '#ffffff',
            border: '#d6d9e4',
            primary: '#4954d6',
            spark: '#d98218',
            success: '#1c9660',
        },
    },
    {
        id: 'botanical',
        name: 'Botanical Ink',
        tagline: 'Jade emerald & coral spark on obsidian',
        dark: {
            bg: '#151917',
            card: '#1e2421',
            border: '#333d38',
            primary: '#42cb96',
            spark: '#f0825b',
            success: '#4cd695',
        },
        light: {
            bg: '#f5f7f6',
            card: '#ffffff',
            border: '#d4ddd8',
            primary: '#1b8a61',
            spark: '#d85b33',
            success: '#1c9660',
        },
    },
    {
        id: 'compass',
        name: 'Compass Gold',
        tagline: 'Marigold amber & cerulean on slate',
        dark: {
            bg: '#16181e',
            card: '#1f222a',
            border: '#343947',
            primary: '#f2b844',
            spark: '#49a8e8',
            success: '#4cd695',
        },
        light: {
            bg: '#f6f7f9',
            card: '#ffffff',
            border: '#d8dce4',
            primary: '#c47b14',
            spark: '#1d78c2',
            success: '#1c9660',
        },
    },
    {
        id: 'orchid',
        name: 'Orchid Dusk',
        tagline: 'Orchid violet & crisp teal on warm ash',
        dark: {
            bg: '#18161c',
            card: '#211e27',
            border: '#393443',
            primary: '#b474ea',
            spark: '#46cad1',
            success: '#4cd695',
        },
        light: {
            bg: '#f7f6f9',
            card: '#ffffff',
            border: '#dbd7e2',
            primary: '#873dc7',
            spark: '#1e8a94',
            success: '#1c9660',
        },
    },
    {
        id: 'clay',
        name: 'Atelier Clay',
        tagline: 'Terracotta coral & teal on warm charcoal',
        dark: {
            bg: '#191615',
            card: '#231f1d',
            border: '#3c3532',
            primary: '#e87958',
            spark: '#42c4be',
            success: '#4cd695',
        },
        light: {
            bg: '#f8f6f4',
            card: '#ffffff',
            border: '#e2dcd6',
            primary: '#c94f2d',
            spark: '#1d8c87',
            success: '#1c9660',
        },
    },
    {
        id: 'lagoon',
        name: 'Lagoon',
        tagline: 'Cyan teal & iris violet on deep slate',
        dark: {
            bg: '#14191e',
            card: '#1c232b',
            border: '#303b47',
            primary: '#43c9d6',
            spark: '#9b86f2',
            success: '#4cd695',
        },
        light: {
            bg: '#f4f7f9',
            card: '#ffffff',
            border: '#d4dde3',
            primary: '#158a99',
            spark: '#674fd6',
            success: '#1c9660',
        },
    },
];

const MODE_STORAGE_KEY = 'gabay-theme-mode';
const LEGACY_MODE_STORAGE_KEY = 'gabay-theme';
const COLOR_THEME_STORAGE_KEY = 'gabay-color-theme';

const VALID_MODES: ThemeMode[] = ['dark', 'light', 'system'];
const VALID_COLOR_THEMES: ColorThemeId[] = ['prism', 'botanical', 'compass', 'orchid', 'clay', 'lagoon'];

const themeMode = ref<ThemeMode>('dark');
const colorTheme = ref<ColorThemeId>('prism');
const systemPrefersDark = ref(true);

let initialized = false;
let mediaListenerRefs = 0;
let mediaQueryList: MediaQueryList | null = null;

const resolvedTheme = computed<Theme>(() => {
    if (themeMode.value === 'system') {
        return systemPrefersDark.value ? 'dark' : 'light';
    }
    return themeMode.value;
});

const currentColorTheme = computed<ColorThemeOption>(
    () => COLOR_THEMES.find((option) => option.id === colorTheme.value) ?? COLOR_THEMES[0],
);

function syncDocumentClasses(): void {
    if (typeof document === 'undefined') return;
    document.documentElement.classList.toggle('dark', resolvedTheme.value === 'dark');
    document.documentElement.dataset.theme = colorTheme.value;
}

function setThemeMode(next: ThemeMode): void {
    themeMode.value = next;
    syncDocumentClasses();
    if (typeof localStorage !== 'undefined') {
        localStorage.setItem(MODE_STORAGE_KEY, next);
        localStorage.setItem(LEGACY_MODE_STORAGE_KEY, resolvedTheme.value);
    }
}

function setColorTheme(next: ColorThemeId): void {
    colorTheme.value = next;
    syncDocumentClasses();
    if (typeof localStorage !== 'undefined') {
        localStorage.setItem(COLOR_THEME_STORAGE_KEY, next);
    }
}

function toggleTheme(): void {
    setThemeMode(resolvedTheme.value === 'dark' ? 'light' : 'dark');
}

function handleMediaChange(event: MediaQueryListEvent): void {
    systemPrefersDark.value = event.matches;
    if (themeMode.value === 'system') {
        syncDocumentClasses();
    }
}

function hydrateFromStorage(): void {
    if (typeof window === 'undefined' || initialized) return;
    initialized = true;

    mediaQueryList = window.matchMedia('(prefers-color-scheme: dark)');
    systemPrefersDark.value = mediaQueryList.matches;

    const storedMode = localStorage.getItem(MODE_STORAGE_KEY);
    if (storedMode && VALID_MODES.includes(storedMode as ThemeMode)) {
        themeMode.value = storedMode as ThemeMode;
    } else {
        const legacy = localStorage.getItem(LEGACY_MODE_STORAGE_KEY);
        themeMode.value = legacy === 'light' || legacy === 'dark' ? legacy : 'dark';
    }

    const storedColor = localStorage.getItem(COLOR_THEME_STORAGE_KEY);
    if (storedColor && VALID_COLOR_THEMES.includes(storedColor as ColorThemeId)) {
        colorTheme.value = storedColor as ColorThemeId;
    } else {
        colorTheme.value = 'prism';
    }

    syncDocumentClasses();
}

export function useTheme() {
    onMounted(() => {
        hydrateFromStorage();
        if (mediaQueryList && mediaListenerRefs === 0) {
            mediaQueryList.addEventListener('change', handleMediaChange);
        }
        mediaListenerRefs += 1;
    });

    onBeforeUnmount(() => {
        mediaListenerRefs = Math.max(0, mediaListenerRefs - 1);
        if (mediaQueryList && mediaListenerRefs === 0) {
            mediaQueryList.removeEventListener('change', handleMediaChange);
        }
    });

    return {
        theme: resolvedTheme,
        themeMode,
        colorTheme,
        currentColorTheme,
        colorThemes: COLOR_THEMES,
        setThemeMode,
        setColorTheme,
        toggleTheme,
    };
}
