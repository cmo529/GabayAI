import { describe, expect, it } from 'vite-plus/test';

import {
    buildExplainPayload,
    buildQuizSummaryPayload,
    isAnswerCorrect,
    levenshteinDistance,
    matchesShortAnswer,
    matchingScoreSummary,
    normalizeShortAnswer,
    resolveCorrectIndices,
} from '@/lib/quiz';
import type { QuizQuestion } from '@/types/gabay';

function makeQuestion(overrides: Partial<QuizQuestion>): QuizQuestion {
    return {
        id: 1,
        deck_id: 1,
        source_chunk_index: 0,
        question_type: 'single_choice',
        question: 'Sample question',
        options: ['A', 'B', 'C', 'D'],
        correct_index: 0,
        correct_indices: [0],
        matching_pairs: [],
        rationale: 'Because A.',
        ...overrides,
    };
}

describe('quiz helpers', () => {
    it('resolves and grades single_choice and true_false questions', () => {
        const single = makeQuestion({ id: 1, correct_index: 2, correct_indices: [] });
        expect(resolveCorrectIndices(single)).toEqual([2]);
        expect(isAnswerCorrect(single, { kind: 'single', index: 2 })).toBe(true);
        expect(isAnswerCorrect(single, { kind: 'single', index: 1 })).toBe(false);

        const tf = makeQuestion({
            id: 2,
            question_type: 'true_false',
            options: ['True', 'False'],
            correct_index: 1,
            correct_indices: [1],
        });
        expect(isAnswerCorrect(tf, { kind: 'single', index: 1 })).toBe(true);
        expect(isAnswerCorrect(tf, { kind: 'single', index: 0 })).toBe(false);
    });

    it('grades multiple_select regardless of selection order', () => {
        const multi = makeQuestion({
            id: 3,
            question_type: 'multiple_select',
            correct_index: 1,
            correct_indices: [3, 1],
        });
        expect(resolveCorrectIndices(multi)).toEqual([1, 3]);
        expect(isAnswerCorrect(multi, { kind: 'multiple', indices: [3, 1] })).toBe(true);
        expect(isAnswerCorrect(multi, { kind: 'multiple', indices: [1] })).toBe(false);
        expect(isAnswerCorrect(multi, { kind: 'multiple', indices: [1, 2] })).toBe(false);
    });

    it('grades matching questions and computes pair counts', () => {
        const matching = makeQuestion({
            id: 4,
            question_type: 'matching',
            options: [],
            matching_pairs: [
                { left: 'TCP', right: 'Ordered' },
                { left: 'UDP', right: 'Datagrams' },
                { left: 'DNS', right: 'Names' },
            ],
        });

        expect(isAnswerCorrect(matching, { kind: 'matching', matches: [0, 1, 2] })).toBe(true);
        expect(isAnswerCorrect(matching, { kind: 'matching', matches: [0, 2, 1] })).toBe(false);
        expect(matchingScoreSummary(matching, { kind: 'matching', matches: [0, 2, 1] })).toEqual({
            matchedCorrect: 1,
            total: 3,
        });
    });

    it('builds explain and quiz summary payloads cleanly', () => {
        const single = makeQuestion({ id: 10 });
        const multi = makeQuestion({ id: 11, question_type: 'multiple_select', correct_indices: [0, 2] });
        const matching = makeQuestion({
            id: 12,
            question_type: 'matching',
            options: [],
            matching_pairs: [
                { left: 'A', right: '1' },
                { left: 'B', right: '2' },
            ],
        });

        expect(buildExplainPayload(single, { kind: 'single', index: 2 })).toEqual({ selected_index: 2 });
        expect(buildExplainPayload(multi, { kind: 'multiple', indices: [0, 2] })).toEqual({
            selected_indices: [0, 2],
        });
        expect(buildExplainPayload(matching, { kind: 'matching', matches: [1, 0] })).toEqual({
            selected_matches: [1, 0],
        });

        const summary = buildQuizSummaryPayload([single, multi, matching], {
            10: { kind: 'single', index: 0 },
            12: { kind: 'matching', matches: [0, 1] },
        });
        expect(summary).toEqual({
            results: [
                { question_id: 10, selected_index: 0 },
                { question_id: 12, selected_matches: [0, 1] },
            ],
        });
    });

    it('normalizes and fuzzy-matches short_answer questions and honors AI grading overrides', () => {
        expect(normalizeShortAnswer('  The Transmission Control Protocol! ')).toBe('transmission control protocol');
        expect(normalizeShortAnswer('C++')).toBe('c++');
        expect(normalizeShortAnswer('HTTP/2')).toBe('http/2');
        expect(normalizeShortAnswer('802.11')).toBe('802.11');
        expect(levenshteinDistance('protocol', 'protcol')).toBe(1);

        const shortQ = makeQuestion({
            id: 20,
            question_type: 'short_answer',
            options: [],
            accepted_answers: ['Transmission Control Protocol', 'TCP'],
        });

        expect(matchesShortAnswer('the transmission control protocol', shortQ.accepted_answers)).toBe(true);
        expect(matchesShortAnswer('Transmision Control Protcol', shortQ.accepted_answers)).toBe(true);
        expect(matchesShortAnswer('tc', shortQ.accepted_answers)).toBe(false);

        expect(isAnswerCorrect(shortQ, { kind: 'short_answer', text: 'TCP' })).toBe(true);
        expect(isAnswerCorrect(shortQ, { kind: 'short_answer', text: 'UDP' })).toBe(false);
        expect(
            isAnswerCorrect(shortQ, {
                kind: 'short_answer',
                text: 'reliable byte stream protocol',
                aiGradedCorrect: true,
                gradedBy: 'ai',
            }),
        ).toBe(true);

        expect(
            buildExplainPayload(shortQ, {
                kind: 'short_answer',
                text: 'reliable byte stream protocol',
                aiGradedCorrect: true,
            }),
        ).toEqual({
            submitted_text: 'reliable byte stream protocol',
            ai_graded_correct: true,
        });
    });
});
