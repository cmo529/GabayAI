import { describe, expect, it } from 'vite-plus/test';

import {
    detectTabularFormat,
    parseTabularCards,
    serializeCardsToAnkiTsv,
    serializeCardsToCsv,
    serializeCardsToTsv,
} from '@/lib/cardTabular';

describe('cardTabular helpers', () => {
    it('parses headered CSV with quoted commas, escaped quotes, and multiline cells', () => {
        const csv = [
            '\uFEFFQuestion,Answer,Hint,Notes,Source',
            '"What is ""TLB""?","Translation Lookaside Buffer\nCaches page translations","Hardware",,Slide 4',
            'What is DMA?,Direct Memory Access,Hardware,"Bypasses CPU for bulk transfers",Page 9',
        ].join('\n');

        const parsed = parseTabularCards(csv, 'csv');
        expect(parsed).toEqual([
            {
                front: 'What is "TLB"?',
                back: 'Translation Lookaside Buffer\nCaches page translations',
                hint: 'Hardware',
                explanation: null,
                source_citation: 'Slide 4',
            },
            {
                front: 'What is DMA?',
                back: 'Direct Memory Access',
                hint: 'Hardware',
                explanation: 'Bypasses CPU for bulk transfers',
                source_citation: 'Page 9',
            },
        ]);
    });

    it('parses Anki directives and headerless tab-separated cards', () => {
        const anki = [
            '#separator:tab',
            '#html:false',
            '#tags column:3',
            'TCP\tReliable stream\tNetworking',
            'UDP\tDatagrams\tNetworking',
        ].join('\n');

        expect(detectTabularFormat(anki)).toBe('anki');
        expect(parseTabularCards(anki)).toEqual([
            { front: 'TCP', back: 'Reliable stream', hint: null, explanation: null, source_citation: null },
            { front: 'UDP', back: 'Datagrams', hint: null, explanation: null, source_citation: null },
        ]);
    });

    it('round-trips CSV, TSV, and Anki TSV exports cleanly', () => {
        const cards = [
            {
                front: 'Q1, with comma',
                back: 'A1 "quoted"',
                hint: 'H1',
                explanation: 'E1',
                source_citation: 'S1',
            },
        ];

        const csv = serializeCardsToCsv(cards);
        expect(parseTabularCards(csv, 'csv')).toEqual(cards);

        const tsv = serializeCardsToTsv(cards);
        expect(parseTabularCards(tsv, 'tsv')).toEqual(cards);

        const anki = serializeCardsToAnkiTsv(cards, ['Computer Science', 'Systems']);
        expect(anki.startsWith('#separator:tab\n#html:false\n#tags column:3\n')).toBe(true);
        expect(anki).toContain('Computer_Science Systems');
        expect(parseTabularCards(anki, 'anki')).toEqual([
            { front: 'Q1, with comma', back: 'A1 "quoted"', hint: null, explanation: null, source_citation: null },
        ]);
    });

    it('rejects malformed payloads cleanly', () => {
        expect(() => parseTabularCards('   ')).toThrow(/empty/i);
        expect(() => parseTabularCards('front,back\n"unterminated,answer')).toThrow(/unterminated/i);
        expect(() => parseTabularCards('OnlyOneColumn')).toThrow(/two columns/i);
    });
});
