import type { QuizQuestion, QuizQuestionType } from '@/types/gabay';

export type QuizAnswer =
    | { kind: 'single'; index: number }
    | { kind: 'multiple'; indices: number[] }
    | { kind: 'matching'; matches: number[] };

export interface ShuffledOption {
    text: string;
    originalIndex: number;
}

export interface ShuffledRightItem {
    text: string;
    originalIndex: number;
}

export interface SessionQuizQuestion extends QuizQuestion {
    shuffledOptions: ShuffledOption[];
    shuffledRightItems: ShuffledRightItem[];
}

export function questionTypeLabel(type: QuizQuestionType): string {
    switch (type) {
        case 'single_choice':
            return 'Single Choice';
        case 'multiple_select':
            return 'Multiple Answer';
        case 'true_false':
            return 'True / False';
        case 'matching':
            return 'Matching';
    }
}

export function resolveCorrectIndices(question: QuizQuestion): number[] {
    if (question.question_type === 'matching') {
        return [];
    }

    const len = question.options.length;
    const raw = Array.isArray(question.correct_indices) ? question.correct_indices : [];
    const valid = raw.filter((idx) => Number.isInteger(idx) && idx >= 0 && idx < len);

    if (
        valid.length === 0 &&
        Number.isInteger(question.correct_index) &&
        question.correct_index >= 0 &&
        question.correct_index < len
    ) {
        valid.push(question.correct_index);
    }

    return [...new Set(valid)].sort((a, b) => a - b);
}

export function isAnswerCorrect(question: QuizQuestion, answer: QuizAnswer | undefined): boolean {
    if (!answer) {
        return false;
    }

    if (question.question_type === 'matching') {
        if (answer.kind !== 'matching') return false;
        const pairs = question.matching_pairs;
        if (pairs.length === 0 || answer.matches.length !== pairs.length) return false;
        return answer.matches.every((rightIdx, leftIdx) => rightIdx === leftIdx);
    }

    const expected = resolveCorrectIndices(question);
    if (expected.length === 0) {
        return false;
    }

    if (question.question_type === 'multiple_select') {
        if (answer.kind !== 'multiple') return false;
        const chosen = [...new Set(answer.indices)].sort((a, b) => a - b);
        if (chosen.length !== expected.length) return false;
        return chosen.every((idx, pos) => idx === expected[pos]);
    }

    if (answer.kind !== 'single') {
        return false;
    }

    return expected.includes(answer.index);
}

export function matchingScoreSummary(
    question: QuizQuestion,
    answer: QuizAnswer | undefined,
): { matchedCorrect: number; total: number } | null {
    if (question.question_type !== 'matching') {
        return null;
    }

    const total = question.matching_pairs.length;
    if (!answer || answer.kind !== 'matching') {
        return { matchedCorrect: 0, total };
    }

    const matchedCorrect = question.matching_pairs.reduce(
        (acc, _pair, leftIdx) => acc + (answer.matches[leftIdx] === leftIdx ? 1 : 0),
        0,
    );

    return { matchedCorrect, total };
}

export function buildExplainPayload(question: QuizQuestion, answer: QuizAnswer | undefined): Record<string, unknown> {
    if (question.question_type === 'matching') {
        return {
            selected_matches: answer?.kind === 'matching' ? answer.matches : [],
        };
    }

    if (question.question_type === 'multiple_select') {
        return {
            selected_indices: answer?.kind === 'multiple' ? answer.indices : [],
        };
    }

    return {
        selected_index: answer?.kind === 'single' ? answer.index : 0,
    };
}

export interface QuizSummaryResultPayload {
    question_id: number;
    selected_index?: number;
    selected_indices?: number[];
    selected_matches?: number[];
}

export function buildQuizSummaryPayload(
    questions: QuizQuestion[],
    answers: Record<number, QuizAnswer>,
): { results: QuizSummaryResultPayload[] } {
    const results: QuizSummaryResultPayload[] = [];

    for (const question of questions) {
        const answer = answers[question.id];
        if (!answer) continue;

        const answerPayload = buildExplainPayload(question, answer) as Omit<QuizSummaryResultPayload, 'question_id'>;
        results.push({
            question_id: question.id,
            ...answerPayload,
        });
    }

    return { results };
}

export function deterministicShuffledIndices(count: number, seed: number): number[] {
    const indices = Array.from({ length: count }, (_, i) => i);
    if (count < 2) {
        return indices;
    }

    let state = (seed ^ 0x9e3779b9) >>> 0;
    for (let i = count - 1; i > 0; i -= 1) {
        state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
        const j = state % (i + 1);
        [indices[i], indices[j]] = [indices[j], indices[i]];
    }

    if (indices.every((val, idx) => val === idx)) {
        [indices[0], indices[1]] = [indices[1], indices[0]];
    }

    return indices;
}
