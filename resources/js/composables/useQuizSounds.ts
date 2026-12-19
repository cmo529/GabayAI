import { onBeforeUnmount, onMounted, ref } from 'vue';

import { playQuizSoundCue, QUIZ_SOUND_VOLUME_OPTIONS, type QuizSoundCue, type QuizSoundVolume } from '@/lib/quizAudio';

const SOUND_ENABLED_STORAGE_KEY = 'gabay-quiz-sound-enabled';
const SOUND_VOLUME_STORAGE_KEY = 'gabay-quiz-sound-volume';

const VALID_VOLUMES: QuizSoundVolume[] = ['soft', 'balanced', 'clear'];

const soundEnabled = ref<boolean>(true);
const soundVolume = ref<QuizSoundVolume>('balanced');

let initialized = false;
let storageListenerRefs = 0;

function readEnabledFromStorage(raw: string | null): boolean | null {
    if (raw === 'true') return true;
    if (raw === 'false') return false;
    return null;
}

function readVolumeFromStorage(raw: string | null): QuizSoundVolume | null {
    if (raw && VALID_VOLUMES.includes(raw as QuizSoundVolume)) {
        return raw as QuizSoundVolume;
    }
    return null;
}

function hydrateFromStorage(): void {
    if (typeof window === 'undefined' || initialized) {
        return;
    }
    initialized = true;

    try {
        const storedEnabled = readEnabledFromStorage(localStorage.getItem(SOUND_ENABLED_STORAGE_KEY));
        if (storedEnabled !== null) {
            soundEnabled.value = storedEnabled;
        }

        const storedVolume = readVolumeFromStorage(localStorage.getItem(SOUND_VOLUME_STORAGE_KEY));
        if (storedVolume !== null) {
            soundVolume.value = storedVolume;
        }
    } catch {
        // Ignore storage read errors in restricted browsing contexts.
    }
}

function handleStorageChange(event: StorageEvent): void {
    if (event.key === SOUND_ENABLED_STORAGE_KEY) {
        const parsed = readEnabledFromStorage(event.newValue);
        soundEnabled.value = parsed ?? true;
    } else if (event.key === SOUND_VOLUME_STORAGE_KEY) {
        const parsed = readVolumeFromStorage(event.newValue);
        soundVolume.value = parsed ?? 'balanced';
    }
}

function setSoundEnabled(enabled: boolean): void {
    soundEnabled.value = enabled;
    if (typeof localStorage !== 'undefined') {
        try {
            localStorage.setItem(SOUND_ENABLED_STORAGE_KEY, String(enabled));
        } catch {
            // Ignore storage write errors.
        }
    }
}

function toggleSoundEnabled(): boolean {
    const next = !soundEnabled.value;
    setSoundEnabled(next);
    return next;
}

function setSoundVolume(volume: QuizSoundVolume): void {
    soundVolume.value = volume;
    if (typeof localStorage !== 'undefined') {
        try {
            localStorage.setItem(SOUND_VOLUME_STORAGE_KEY, volume);
        } catch {
            // Ignore storage write errors.
        }
    }
}

function playAnswerCue(isCorrect: boolean): void {
    if (!soundEnabled.value) {
        return;
    }
    playQuizSoundCue(isCorrect ? 'correct' : 'incorrect', soundVolume.value);
}

function playBattleCue(cue: QuizSoundCue): void {
    if (!soundEnabled.value) {
        return;
    }
    playQuizSoundCue(cue, soundVolume.value);
}

function previewCue(cue: QuizSoundCue): void {
    playQuizSoundCue(cue, soundVolume.value);
}

export function useQuizSounds() {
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
        soundEnabled,
        soundVolume,
        volumeOptions: QUIZ_SOUND_VOLUME_OPTIONS,
        setSoundEnabled,
        toggleSoundEnabled,
        setSoundVolume,
        playAnswerCue,
        playBattleCue,
        previewCue,
    };
}
