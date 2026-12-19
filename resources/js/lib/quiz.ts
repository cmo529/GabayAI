import type { QuizQuestion, QuizQuestionType } from '@/types/gabay';

export type QuizAnswer =
    | { kind: 'single'; index: number }
    | { kind: 'multiple'; indices: number[] }
    | { kind: 'matching'; matches: number[] }
    | {
          kind: 'short_answer';
          text: string;
          aiGradedCorrect?: boolean;
          aiFeedback?: string;
          gradedBy?: 'local' | 'ai';
      };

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
        case 'short_answer':
            return 'Short Answer';
    }
}

export function normalizeShortAnswer(raw: string): string {
    const trimmedInput = raw.trim().toLowerCase();
    let cleaned = '';
    let prevSpace = true;

    for (let i = 0; i < trimmedInput.length; i += 1) {
        const ch = trimmedInput[i];
        const prev = i > 0 ? trimmedInput[i - 1] : '';
        const next = i + 1 < trimmedInput.length ? trimmedInput[i + 1] : '';
        const isAlnum = /[\p{L}\p{N}]/u.test(ch);
        const keepChar =
            isAlnum || ch === '+' || ch === '#' || ch === '/' || (ch === '.' && /\d/.test(prev) && /\d/.test(next));

        if (keepChar) {
            cleaned += ch;
            prevSpace = false;
        } else if (!prevSpace) {
            cleaned += ' ';
            prevSpace = true;
        }
    }

    const trimmed = cleaned.trim();
    for (const prefix of ['the ', 'an ', 'a ']) {
        if (trimmed.startsWith(prefix)) {
            const rest = trimmed.slice(prefix.length).trim();
            if (rest.length > 0) {
                return rest;
            }
        }
    }

    return trimmed;
}

export function levenshteinDistance(a: string, b: string): number {
    const aChars = Array.from(a);
    const bChars = Array.from(b);
    const m = aChars.length;
    const n = bChars.length;
    if (m === 0) return n;
    if (n === 0) return m;

    let prev = Array.from({ length: n + 1 }, (_, idx) => idx);
    let curr = Array.from({ length: n + 1 }, () => 0);

    for (let i = 0; i < m; i += 1) {
        curr[0] = i + 1;
        for (let j = 0; j < n; j += 1) {
            const cost = aChars[i] === bChars[j] ? 0 : 1;
            curr[j + 1] = Math.min(curr[j] + 1, prev[j + 1] + 1, prev[j] + cost);
        }
        [prev, curr] = [curr, prev];
    }

    return prev[n];
}

export function matchesShortAnswer(submitted: string, acceptedAnswers: string[] = []): boolean {
    const normSub = normalizeShortAnswer(submitted);
    if (!normSub) {
        return false;
    }

    for (const accepted of acceptedAnswers) {
        const normAcc = normalizeShortAnswer(accepted);
        if (!normAcc) continue;
        if (normSub === normAcc) {
            return true;
        }

        const accLen = Array.from(normAcc).length;
        const subLen = Array.from(normSub).length;
        if (accLen < 4 || subLen < 4) {
            continue;
        }

        const maxLen = Math.max(accLen, subLen);
        const dist = levenshteinDistance(normSub, normAcc);
        if (accLen <= 7) {
            if (dist <= 1) return true;
        } else if (dist <= 2 && dist / maxLen <= 0.2) {
            return true;
        }
    }

    return false;
}

export function resolveShortAnswerAccepted(question: QuizQuestion): string[] {
    if (Array.isArray(question.accepted_answers) && question.accepted_answers.length > 0) {
        return question.accepted_answers.filter((item) => item.trim().length > 0);
    }
    return question.options.filter((item) => item.trim().length > 0);
}

export function resolveCorrectIndices(question: QuizQuestion): number[] {
    if (question.question_type === 'matching' || question.question_type === 'short_answer') {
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

    if (question.question_type === 'short_answer') {
        if (answer.kind !== 'short_answer') return false;
        if (typeof answer.aiGradedCorrect === 'boolean') {
            return answer.aiGradedCorrect;
        }
        return matchesShortAnswer(answer.text, resolveShortAnswerAccepted(question));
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

    if (question.question_type === 'short_answer') {
        const payload: Record<string, unknown> = {
            submitted_text: answer?.kind === 'short_answer' ? answer.text : '',
        };
        if (answer?.kind === 'short_answer' && typeof answer.aiGradedCorrect === 'boolean') {
            payload.ai_graded_correct = answer.aiGradedCorrect;
        }
        return payload;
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
    submitted_text?: string;
    ai_graded_correct?: boolean;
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
