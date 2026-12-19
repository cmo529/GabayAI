import type { ReviewRating, SchedulerAlgorithm } from '@/types/gabay';

export const DEFAULT_EASE_FACTOR = 2.5;
export const MIN_EASE_FACTOR = 1.3;
export const AGAIN_REQUEUE_MINUTES = 10;
export const MAX_INTERVAL_DAYS = 36_500;

export const FSRS_W = [
    0.4072, 1.1829, 3.1262, 15.4722, 7.2102, 0.5316, 1.0651, 0.0234, 1.616, 0.1544, 1.0824, 1.9813, 0.0953, 0.2975,
    2.2042, 0.2407, 2.9466,
] as const;
const FSRS_FACTOR = 19 / 81;
const FSRS_DECAY = -0.5;
const FSRS_REQUEST_RETENTION = 0.9;

export interface CardScheduleState {
    ease_factor: number;
    interval_days: number;
    repetitions: number;
    fsrs_stability?: number | null;
    fsrs_difficulty?: number | null;
    fsrs_lapses?: number;
    last_reviewed_at?: string | null;
}

export interface CardSchedulePreview {
    easeFactor: number;
    intervalDays: number;
    repetitions: number;
    fsrsStability: number | null;
    fsrsDifficulty: number | null;
    fsrsLapses: number;
    requeueMinutes: number | null;
    label: string;
}

function sm2Quality(rating: ReviewRating): number {
    switch (rating) {
        case 'again':
            return 1;
        case 'hard':
            return 3;
        case 'good':
            return 4;
        case 'easy':
            return 5;
    }
}

export function formatIntervalLabel(intervalDays: number, requeueMinutes?: number | null): string {
    if (requeueMinutes && requeueMinutes > 0) {
        return `${requeueMinutes}m`;
    }
    if (intervalDays <= 0) {
        return `${AGAIN_REQUEUE_MINUTES}m`;
    }
    if (intervalDays < 30) {
        return `${intervalDays}d`;
    }
    if (intervalDays < 365) {
        const months = Math.round(intervalDays / 30);
        return `${months}mo`;
    }
    const years = Math.round((intervalDays / 365) * 10) / 10;
    return `${years}y`;
}

function roundTwo(value: number): number {
    return Math.round(value * 100) / 100;
}

function clamp(value: number, min: number, max: number): number {
    return Math.min(Math.max(value, min), max);
}

function ratingIndex(rating: ReviewRating): number {
    switch (rating) {
        case 'again':
            return 0;
        case 'hard':
            return 1;
        case 'good':
            return 2;
        case 'easy':
            return 3;
    }
}

function fsrsGrade(rating: ReviewRating): number {
    return ratingIndex(rating) + 1;
}

function fsrsNextInterval(stability: number): number {
    const raw = (stability / FSRS_FACTOR) * (Math.pow(FSRS_REQUEST_RETENTION, 1 / FSRS_DECAY) - 1);
    return clamp(Math.round(raw), 1, MAX_INTERVAL_DAYS);
}

function previewFsrs(current: CardScheduleState, rating: ReviewRating, nowMs: number): CardSchedulePreview {
    const g = fsrsGrade(rating);
    const baseEf = Number.isFinite(current.ease_factor)
        ? Math.max(current.ease_factor, MIN_EASE_FACTOR)
        : DEFAULT_EASE_FACTOR;
    const prevStability = current.fsrs_stability ?? 0;
    const prevDifficulty = current.fsrs_difficulty ?? 0;
    const prevLapses = current.fsrs_lapses ?? 0;

    const isBrandNew =
        prevStability <= 0 && prevDifficulty <= 0 && current.interval_days === 0 && current.repetitions === 0;

    if (isBrandNew) {
        const sInit = Math.max(FSRS_W[ratingIndex(rating)], 0.1);
        const dInit = clamp(FSRS_W[4] - Math.exp(FSRS_W[5] * (g - 1)) + 1, 1, 10);

        if (rating === 'again') {
            return {
                easeFactor: baseEf,
                intervalDays: 0,
                repetitions: 0,
                fsrsStability: roundTwo(sInit),
                fsrsDifficulty: roundTwo(dInit),
                fsrsLapses: prevLapses + 1,
                requeueMinutes: AGAIN_REQUEUE_MINUTES,
                label: formatIntervalLabel(0, AGAIN_REQUEUE_MINUTES),
            };
        }

        const ivl = fsrsNextInterval(sInit);
        return {
            easeFactor: baseEf,
            intervalDays: ivl,
            repetitions: 1,
            fsrsStability: roundTwo(sInit),
            fsrsDifficulty: roundTwo(dInit),
            fsrsLapses: prevLapses,
            requeueMinutes: null,
            label: formatIntervalLabel(ivl),
        };
    }

    let sPrev: number;
    let dPrev: number;
    if (prevStability > 0) {
        sPrev = Math.max(prevStability, 0.1);
        dPrev = prevDifficulty > 0 ? clamp(prevDifficulty, 1, 10) : clamp(11 - (baseEf - 1.3) * 3, 1, 10);
    } else {
        sPrev = Math.max(current.interval_days, 1);
        dPrev = clamp(11 - (baseEf - 1.3) * 3, 1, 10);
    }

    let elapsedDays = Math.max(current.interval_days, 0);
    if (current.last_reviewed_at) {
        const parsedMs = Date.parse(current.last_reviewed_at);
        if (Number.isFinite(parsedMs)) {
            elapsedDays = Math.max((nowMs - parsedMs) / 86_400_000, 0);
        }
    }

    const d0Easy = FSRS_W[4] - Math.exp(FSRS_W[5] * 3) + 1;
    const nextDRaw = dPrev - FSRS_W[6] * (g - 3);
    const dNext = clamp(FSRS_W[7] * d0Easy + (1 - FSRS_W[7]) * nextDRaw, 1, 10);

    let sNext: number;
    if (elapsedDays < 1) {
        sNext = Math.max(sPrev * Math.exp(0.4 * (g - 2.5)), 0.1);
    } else {
        const r = Math.pow(1 + (FSRS_FACTOR * elapsedDays) / sPrev, FSRS_DECAY);
        if (rating === 'again') {
            const sFail =
                FSRS_W[11] *
                Math.pow(dNext, -FSRS_W[12]) *
                (Math.pow(sPrev + 1, FSRS_W[13]) - 1) *
                Math.exp((1 - r) * FSRS_W[14]);
            sNext = clamp(sFail, 0.1, sPrev);
        } else {
            const hardPenalty = rating === 'hard' ? FSRS_W[15] : 1;
            const easyBonus = rating === 'easy' ? FSRS_W[16] : 1;
            const sRecall =
                sPrev *
                (1 +
                    Math.exp(FSRS_W[8]) *
                        (11 - dNext) *
                        Math.pow(sPrev, -FSRS_W[9]) *
                        (Math.exp(FSRS_W[10] * (1 - r)) - 1) *
                        hardPenalty *
                        easyBonus);
            sNext = Math.max(sRecall, sPrev + 0.1);
        }
    }

    if (rating === 'again') {
        return {
            easeFactor: baseEf,
            intervalDays: 0,
            repetitions: 0,
            fsrsStability: roundTwo(sNext),
            fsrsDifficulty: roundTwo(dNext),
            fsrsLapses: prevLapses + 1,
            requeueMinutes: AGAIN_REQUEUE_MINUTES,
            label: formatIntervalLabel(0, AGAIN_REQUEUE_MINUTES),
        };
    }

    const ivl = fsrsNextInterval(sNext);
    return {
        easeFactor: baseEf,
        intervalDays: ivl,
        repetitions: current.repetitions + 1,
        fsrsStability: roundTwo(sNext),
        fsrsDifficulty: roundTwo(dNext),
        fsrsLapses: prevLapses,
        requeueMinutes: null,
        label: formatIntervalLabel(ivl),
    };
}

export function previewCardSchedule(
    current: CardScheduleState,
    rating: ReviewRating,
    scheduler: SchedulerAlgorithm = 'sm2',
    nowMs: number = Date.now(),
): CardSchedulePreview {
    if (scheduler === 'fsrs') {
        return previewFsrs(current, rating, nowMs);
    }

    const existingFsrs = {
        fsrsStability: current.fsrs_stability ?? null,
        fsrsDifficulty: current.fsrs_difficulty ?? null,
        fsrsLapses: current.fsrs_lapses ?? 0,
    };

    const q = sm2Quality(rating);
    const baseEf = Number.isFinite(current.ease_factor)
        ? Math.max(current.ease_factor, MIN_EASE_FACTOR)
        : DEFAULT_EASE_FACTOR;
    const delta = 0.1 - (5.0 - q) * (0.08 + (5.0 - q) * 0.02);
    const newEf = roundTwo(Math.max(baseEf + delta, MIN_EASE_FACTOR));

    if (rating === 'again') {
        return {
            easeFactor: newEf,
            intervalDays: 0,
            repetitions: 0,
            ...existingFsrs,
            requeueMinutes: AGAIN_REQUEUE_MINUTES,
            label: formatIntervalLabel(0, AGAIN_REQUEUE_MINUTES),
        };
    }

    const baseInterval = Math.min(Math.max(current.interval_days, 1), MAX_INTERVAL_DAYS);

    if (rating === 'hard') {
        let nextInterval: number;
        if (current.repetitions === 0) {
            nextInterval = 1;
        } else if (current.repetitions === 1) {
            nextInterval = 3;
        } else {
            const scaled = Math.round(baseInterval * 1.2);
            nextInterval = Math.min(Math.max(scaled, baseInterval + 1), MAX_INTERVAL_DAYS);
        }

        return {
            easeFactor: newEf,
            intervalDays: nextInterval,
            repetitions: current.repetitions + 1,
            ...existingFsrs,
            requeueMinutes: null,
            label: formatIntervalLabel(nextInterval),
        };
    }

    if (rating === 'good') {
        let nextInterval: number;
        if (current.repetitions === 0) {
            nextInterval = 1;
        } else if (current.repetitions === 1) {
            nextInterval = 6;
        } else {
            nextInterval = Math.min(Math.max(Math.round(baseInterval * newEf), 1), MAX_INTERVAL_DAYS);
        }

        return {
            easeFactor: newEf,
            intervalDays: nextInterval,
            repetitions: current.repetitions + 1,
            ...existingFsrs,
            requeueMinutes: null,
            label: formatIntervalLabel(nextInterval),
        };
    }

    let nextInterval: number;
    if (current.repetitions === 0) {
        nextInterval = 4;
    } else if (current.repetitions === 1) {
        nextInterval = 10;
    } else {
        nextInterval = Math.min(Math.max(Math.round(baseInterval * newEf * 1.3), 4), MAX_INTERVAL_DAYS);
    }

    return {
        easeFactor: newEf,
        intervalDays: nextInterval,
        repetitions: current.repetitions + 1,
        ...existingFsrs,
        requeueMinutes: null,
        label: formatIntervalLabel(nextInterval),
    };
}
