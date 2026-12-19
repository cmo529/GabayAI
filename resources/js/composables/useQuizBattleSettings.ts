import { onBeforeUnmount, onMounted, ref } from 'vue';

import { BATTLE_LIVES_OPTIONS, type BattleStartingLives } from '@/lib/quizBattle';

const BATTLE_ENABLED_STORAGE_KEY = 'gabay-quiz-battle-enabled';
const BATTLE_LIVES_STORAGE_KEY = 'gabay-quiz-battle-lives';

const VALID_LIVES: readonly BattleStartingLives[] = [1, 3, 5];

const battleModeEnabled = ref<boolean>(false);
const battleStartingLives = ref<BattleStartingLives>(3);

let initialized = false;
let storageListenerRefs = 0;

function readEnabledFromStorage(raw: string | null): boolean | null {
    if (raw === 'true') return true;
    if (raw === 'false') return false;
    return null;
}

function readLivesFromStorage(raw: string | null): BattleStartingLives | null {
    if (raw === null || raw.trim() === '') {
        return null;
    }
    const parsed = Number(raw);
    if (VALID_LIVES.includes(parsed as BattleStartingLives)) {
        return parsed as BattleStartingLives;
    }
    return null;
}

function hydrateFromStorage(): void {
    if (typeof window === 'undefined' || initialized) {
        return;
    }
    initialized = true;

    try {
        const storedEnabled = readEnabledFromStorage(localStorage.getItem(BATTLE_ENABLED_STORAGE_KEY));
        if (storedEnabled !== null) {
            battleModeEnabled.value = storedEnabled;
        }

        const storedLives = readLivesFromStorage(localStorage.getItem(BATTLE_LIVES_STORAGE_KEY));
        if (storedLives !== null) {
            battleStartingLives.value = storedLives;
        }
    } catch {
        // Ignore storage read errors in restricted browsing contexts.
    }
}

function handleStorageChange(event: StorageEvent): void {
    if (event.key === BATTLE_ENABLED_STORAGE_KEY) {
        const parsed = readEnabledFromStorage(event.newValue);
        battleModeEnabled.value = parsed ?? false;
    } else if (event.key === BATTLE_LIVES_STORAGE_KEY) {
        const parsed = readLivesFromStorage(event.newValue);
        battleStartingLives.value = parsed ?? 3;
    }
}

function setBattleModeEnabled(enabled: boolean): void {
    battleModeEnabled.value = enabled;
    if (typeof localStorage !== 'undefined') {
        try {
            localStorage.setItem(BATTLE_ENABLED_STORAGE_KEY, String(enabled));
        } catch {
            // Ignore storage write errors.
        }
    }
}

function toggleBattleModeEnabled(): boolean {
    const next = !battleModeEnabled.value;
    setBattleModeEnabled(next);
    return next;
}

function setBattleStartingLives(lives: BattleStartingLives): void {
    battleStartingLives.value = lives;
    if (typeof localStorage !== 'undefined') {
        try {
            localStorage.setItem(BATTLE_LIVES_STORAGE_KEY, String(lives));
        } catch {
            // Ignore storage write errors.
        }
    }
}

export function useQuizBattleSettings() {
    onMounted(() => {
        hydrateFromStorage();
        if (typeof window !== 'undefined') {
            if (storageListenerRefs === 0) {
                window.addEventListener('storage', handleStorageChange);
            }
            storageListenerRefs += 1;
        }
    });

    onBeforeUnmount(() => {
        if (typeof window !== 'undefined') {
            storageListenerRefs = Math.max(0, storageListenerRefs - 1);
            if (storageListenerRefs === 0) {
                window.removeEventListener('storage', handleStorageChange);
            }
        }
    });

    return {
        battleModeEnabled,
        battleStartingLives,
        livesOptions: BATTLE_LIVES_OPTIONS,
        setBattleModeEnabled,
        toggleBattleModeEnabled,
        setBattleStartingLives,
    };
}
