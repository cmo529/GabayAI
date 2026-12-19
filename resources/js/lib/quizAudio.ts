export type QuizSoundCue =
    | 'correct'
    | 'incorrect'
    | 'battle_hit'
    | 'battle_crit'
    | 'battle_damage'
    | 'battle_heal'
    | 'monster_defeated'
    | 'battle_victory'
    | 'battle_defeat';
export type QuizSoundVolume = 'soft' | 'balanced' | 'clear';

export interface QuizSoundVolumeOption {
    value: QuizSoundVolume;
    label: string;
    gain: number;
}

export const QUIZ_SOUND_VOLUME_OPTIONS: QuizSoundVolumeOption[] = [
    { value: 'soft', label: 'Soft', gain: 0.14 },
    { value: 'balanced', label: 'Balanced', gain: 0.25 },
    { value: 'clear', label: 'Clear', gain: 0.38 },
];

let audioContext: AudioContext | null = null;
let activeCueGain: GainNode | null = null;

function resolveAudioContextConstructor(): typeof AudioContext | null {
    if (typeof window === 'undefined') {
        return null;
    }
    return (
        window.AudioContext ??
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext ??
        null
    );
}

function getOrCreateAudioContext(): AudioContext | null {
    if (audioContext && audioContext.state !== 'closed') {
        return audioContext;
    }

    const AudioCtx = resolveAudioContextConstructor();
    if (!AudioCtx) {
        return null;
    }

    try {
        audioContext = new AudioCtx();
        return audioContext;
    } catch {
        return null;
    }
}

function resolveVolumeGain(volume: QuizSoundVolume): number {
    return QUIZ_SOUND_VOLUME_OPTIONS.find((option) => option.value === volume)?.gain ?? 0.25;
}

function fadeOutActiveCue(ctx: AudioContext): void {
    if (!activeCueGain) {
        return;
    }

    const prevGain = activeCueGain;
    activeCueGain = null;

    try {
        const now = ctx.currentTime;
        prevGain.gain.cancelScheduledValues(now);
        const current = Math.max(prevGain.gain.value, 0.0001);
        prevGain.gain.setValueAtTime(current, now);
        prevGain.gain.exponentialRampToValueAtTime(0.0001, now + 0.018);
    } catch {
        // Ignore cleanup errors on already-completed audio nodes.
    }
}

function scheduleTone(
    ctx: AudioContext,
    destination: AudioNode,
    type: OscillatorType,
    startTime: number,
    duration: number,
    startFreq: number,
    peakGain: number,
    endFreq?: number,
): void {
    const osc = ctx.createOscillator();
    const env = ctx.createGain();

    osc.type = type;
    osc.frequency.setValueAtTime(startFreq, startTime);
    if (endFreq !== undefined && endFreq !== startFreq) {
        osc.frequency.exponentialRampToValueAtTime(endFreq, startTime + duration * 0.72);
    }

    const attack = 0.008;
    const holdEnd = startTime + Math.max(attack + 0.015, duration * 0.32);
    env.gain.setValueAtTime(0.0001, startTime);
    env.gain.linearRampToValueAtTime(peakGain, startTime + attack);
    env.gain.linearRampToValueAtTime(peakGain * 0.7, holdEnd);
    env.gain.exponentialRampToValueAtTime(0.0001, startTime + duration);

    osc.connect(env);
    env.connect(destination);

    osc.start(startTime);
    osc.stop(startTime + duration + 0.02);
}

function resolveFilterCutoff(cue: QuizSoundCue): number {
    switch (cue) {
        case 'correct':
            return 2400;
        case 'incorrect':
            return 1500;
        case 'battle_hit':
            return 2100;
        case 'battle_crit':
            return 3000;
        case 'battle_damage':
            return 1100;
        case 'battle_heal':
            return 2800;
        case 'monster_defeated':
            return 2600;
        case 'battle_victory':
            return 3000;
        case 'battle_defeat':
            return 1200;
    }
}

function scheduleCue(ctx: AudioContext, cue: QuizSoundCue, volume: QuizSoundVolume): void {
    fadeOutActiveCue(ctx);

    const masterGain = ctx.createGain();
    masterGain.gain.setValueAtTime(resolveVolumeGain(volume), ctx.currentTime);

    const filter = ctx.createBiquadFilter();
    filter.type = 'lowpass';
    filter.Q.setValueAtTime(0.7, ctx.currentTime);
    filter.frequency.setValueAtTime(resolveFilterCutoff(cue), ctx.currentTime);

    filter.connect(masterGain);
    masterGain.connect(ctx.destination);
    activeCueGain = masterGain;

    const t = ctx.currentTime + 0.005;

    if (cue === 'correct') {
        // Warm ascending marimba/chime dyad (C5 -> G5 with soft E5 shimmer)
        scheduleTone(ctx, filter, 'sine', t, 0.16, 523.25, 0.58);
        scheduleTone(ctx, filter, 'triangle', t, 0.16, 523.25, 0.1);

        scheduleTone(ctx, filter, 'sine', t + 0.072, 0.24, 783.99, 0.64);
        scheduleTone(ctx, filter, 'sine', t + 0.072, 0.24, 659.25, 0.16);
    } else if (cue === 'incorrect') {
        // Warm, unmistakably audible descending soft-marimba double-note (G4 -> Eb4)
        scheduleTone(ctx, filter, 'sine', t, 0.14, 392.0, 0.54);
        scheduleTone(ctx, filter, 'triangle', t, 0.14, 392.0, 0.42);
        scheduleTone(ctx, filter, 'sine', t, 0.14, 784.0, 0.16);

        scheduleTone(ctx, filter, 'sine', t + 0.095, 0.22, 311.13, 0.56, 302);
        scheduleTone(ctx, filter, 'triangle', t + 0.095, 0.22, 311.13, 0.44, 302);
        scheduleTone(ctx, filter, 'sine', t + 0.095, 0.22, 622.25, 0.16, 604);
    } else if (cue === 'battle_hit') {
        // Crisp impact thump followed by a bright sword-tap ping
        scheduleTone(ctx, filter, 'triangle', t, 0.09, 210, 0.62, 92);
        scheduleTone(ctx, filter, 'sine', t, 0.075, 440, 0.28, 220);
        scheduleTone(ctx, filter, 'sine', t + 0.035, 0.14, 659.25, 0.42, 783.99);
    } else if (cue === 'battle_crit') {
        // Energetic double-strike with shimmering high overtone
        scheduleTone(ctx, filter, 'triangle', t, 0.11, 260, 0.65, 110);
        scheduleTone(ctx, filter, 'sine', t, 0.14, 523.25, 0.48, 659.25);
        scheduleTone(ctx, filter, 'sine', t + 0.055, 0.22, 783.99, 0.58);
        scheduleTone(ctx, filter, 'triangle', t + 0.055, 0.22, 1046.5, 0.34);
        scheduleTone(ctx, filter, 'sine', t + 0.11, 0.24, 1318.51, 0.28);
    } else if (cue === 'battle_damage') {
        // Heavy muted impact thud with brief downward crunch
        scheduleTone(ctx, filter, 'triangle', t, 0.14, 175, 0.68, 72);
        scheduleTone(ctx, filter, 'sawtooth', t, 0.11, 146.83, 0.24, 98);
        scheduleTone(ctx, filter, 'sine', t + 0.06, 0.18, 220, 0.42, 130.81);
    } else if (cue === 'battle_heal') {
        // Gentle sparkling heart-restore arpeggio (F5 -> A5 -> C6)
        scheduleTone(ctx, filter, 'sine', t, 0.14, 698.46, 0.44);
        scheduleTone(ctx, filter, 'sine', t + 0.07, 0.16, 880.0, 0.48);
        scheduleTone(ctx, filter, 'sine', t + 0.14, 0.28, 1046.5, 0.52);
        scheduleTone(ctx, filter, 'triangle', t + 0.14, 0.26, 1046.5, 0.12);
    } else if (cue === 'monster_defeated') {
        // Punchy defeat pop followed by celebratory rising chime
        scheduleTone(ctx, filter, 'triangle', t, 0.16, 220, 0.62, 68);
        scheduleTone(ctx, filter, 'sine', t + 0.06, 0.14, 523.25, 0.46);
        scheduleTone(ctx, filter, 'sine', t + 0.13, 0.16, 659.25, 0.5);
        scheduleTone(ctx, filter, 'sine', t + 0.2, 0.28, 783.99, 0.56);
    } else if (cue === 'battle_victory') {
        // Triumphant ascending fanfare (C5 -> E5 -> G5 -> C6)
        scheduleTone(ctx, filter, 'triangle', t, 0.14, 523.25, 0.36);
        scheduleTone(ctx, filter, 'sine', t, 0.14, 523.25, 0.46);
        scheduleTone(ctx, filter, 'sine', t + 0.09, 0.14, 659.25, 0.48);
        scheduleTone(ctx, filter, 'sine', t + 0.18, 0.16, 783.99, 0.52);
        scheduleTone(ctx, filter, 'sine', t + 0.28, 0.42, 1046.5, 0.58);
        scheduleTone(ctx, filter, 'triangle', t + 0.28, 0.4, 523.25, 0.24);
        scheduleTone(ctx, filter, 'sine', t + 0.28, 0.4, 659.25, 0.2);
    } else {
        // battle_defeat: somber descending minor cadence (A4 -> F4 -> D4 -> A3)
        scheduleTone(ctx, filter, 'sine', t, 0.18, 440.0, 0.46, 428);
        scheduleTone(ctx, filter, 'triangle', t, 0.18, 440.0, 0.22, 428);
        scheduleTone(ctx, filter, 'sine', t + 0.14, 0.18, 349.23, 0.46, 338);
        scheduleTone(ctx, filter, 'sine', t + 0.28, 0.2, 293.66, 0.48, 282);
        scheduleTone(ctx, filter, 'sine', t + 0.44, 0.36, 220.0, 0.52, 206);
        scheduleTone(ctx, filter, 'triangle', t + 0.44, 0.34, 220.0, 0.2, 206);
    }
}

export function playQuizSoundCue(cue: QuizSoundCue, volume: QuizSoundVolume = 'balanced'): void {
    const ctx = getOrCreateAudioContext();
    if (!ctx) {
        return;
    }

    try {
        if (ctx.state === 'suspended') {
            void ctx
                .resume()
                .then(() => {
                    scheduleCue(ctx, cue, volume);
                })
                .catch(() => {});
            return;
        }

        scheduleCue(ctx, cue, volume);
    } catch {
        // Fail silently in unsupported or restricted audio environments.
    }
}
