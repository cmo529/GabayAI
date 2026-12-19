export type QuizSoundCue = 'correct' | 'incorrect';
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

function scheduleCue(ctx: AudioContext, cue: QuizSoundCue, volume: QuizSoundVolume): void {
    fadeOutActiveCue(ctx);

    const masterGain = ctx.createGain();
    masterGain.gain.setValueAtTime(resolveVolumeGain(volume), ctx.currentTime);

    const filter = ctx.createBiquadFilter();
    filter.type = 'lowpass';
    filter.Q.setValueAtTime(0.7, ctx.currentTime);
    filter.frequency.setValueAtTime(cue === 'correct' ? 2400 : 1500, ctx.currentTime);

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
    } else {
        // Warm, unmistakably audible descending soft-marimba double-note (G4 -> Eb4)
        scheduleTone(ctx, filter, 'sine', t, 0.14, 392.0, 0.54);
        scheduleTone(ctx, filter, 'triangle', t, 0.14, 392.0, 0.42);
        scheduleTone(ctx, filter, 'sine', t, 0.14, 784.0, 0.16);

        scheduleTone(ctx, filter, 'sine', t + 0.095, 0.22, 311.13, 0.56, 302);
        scheduleTone(ctx, filter, 'triangle', t + 0.095, 0.22, 311.13, 0.44, 302);
        scheduleTone(ctx, filter, 'sine', t + 0.095, 0.22, 622.25, 0.16, 604);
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
