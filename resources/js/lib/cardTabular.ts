export type TabularFormat = 'csv' | 'tsv' | 'anki';

export interface ParsedTabularCard {
    front: string;
    back: string;
    hint: string | null;
    explanation: string | null;
    source_citation: string | null;
}

export interface TabularCardLike {
    front: string;
    back: string;
    hint?: string | null;
    explanation?: string | null;
    source_citation?: string | null;
}

interface ColumnMapping {
    front: number;
    back: number;
    hint: number | null;
    explanation: number | null;
    source_citation: number | null;
}

export function detectTabularFormat(filenameOrText: string): TabularFormat {
    const lower = filenameOrText.trim().toLowerCase();
    if (lower.endsWith('.csv')) return 'csv';
    if (lower.endsWith('-anki.tsv') || lower.startsWith('#separator:')) return 'anki';
    if (lower.endsWith('.tsv') || lower.endsWith('.txt')) return 'tsv';
    return detectDelimiter(filenameOrText) === '\t' ? 'tsv' : 'csv';
}

function countUnquoted(line: string, target: string): number {
    let inQuotes = false;
    let count = 0;
    for (const ch of line) {
        if (ch === '"') {
            inQuotes = !inQuotes;
        } else if (ch === target && !inQuotes) {
            count += 1;
        }
    }
    return count;
}

function detectDelimiter(body: string): string {
    const firstLine = body.split(/\r?\n/).find((line) => line.trim().length > 0 && !line.trim().startsWith('#')) ?? '';
    const tabs = countUnquoted(firstLine, '\t');
    const commas = countUnquoted(firstLine, ',');
    if (tabs > 0 && tabs >= commas) return '\t';
    if (commas > 0) return ',';
    const semicolons = countUnquoted(firstLine, ';');
    return semicolons > 0 ? ';' : '\t';
}

function parseDelimitedRows(input: string, delimiter: string): string[][] {
    const rows: string[][] = [];
    let currentRow: string[] = [];
    let currentCell = '';
    let inQuotes = false;
    let cellStartedQuoted = false;
    let atCellStart = true;

    const chars = Array.from(input);
    for (let i = 0; i < chars.length; i += 1) {
        const ch = chars[i];
        if (inQuotes) {
            if (ch === '"') {
                if (chars[i + 1] === '"') {
                    currentCell += '"';
                    i += 1;
                } else {
                    inQuotes = false;
                }
            } else {
                currentCell += ch;
            }
            continue;
        }

        if (atCellStart && ch === '"') {
            inQuotes = true;
            cellStartedQuoted = true;
            atCellStart = false;
            continue;
        }

        if (ch === delimiter) {
            currentRow.push(currentCell);
            currentCell = '';
            atCellStart = true;
            cellStartedQuoted = false;
            continue;
        }

        if (ch === '\r' || ch === '\n') {
            if (ch === '\r' && chars[i + 1] === '\n') {
                i += 1;
            }
            currentRow.push(currentCell);
            currentCell = '';
            if (currentRow.some((cell) => cell.trim().length > 0)) {
                rows.push(currentRow);
            }
            currentRow = [];
            atCellStart = true;
            cellStartedQuoted = false;
            continue;
        }

        if (!cellStartedQuoted) {
            atCellStart = false;
        }
        currentCell += ch;
    }

    if (inQuotes) {
        throw new Error('Unterminated quoted field in CSV/TSV payload.');
    }

    if (currentCell.length > 0 || currentRow.length > 0) {
        currentRow.push(currentCell);
        if (currentRow.some((cell) => cell.trim().length > 0)) {
            rows.push(currentRow);
        }
    }

    return rows;
}

function detectHeaderMapping(header: string[]): ColumnMapping | null {
    let front: number | null = null;
    let back: number | null = null;
    let hint: number | null = null;
    let explanation: number | null = null;
    let sourceCitation: number | null = null;
    let recognizedAny = false;

    for (let idx = 0; idx < header.length; idx += 1) {
        const normalized = header[idx]
            .trim()
            .toLowerCase()
            .replace(/[\s-]+/g, '_');
        if (
            (normalized === 'front' || normalized === 'question' || normalized === 'term' || normalized === 'prompt') &&
            front === null
        ) {
            front = idx;
            recognizedAny = true;
        } else if (
            (normalized === 'back' ||
                normalized === 'answer' ||
                normalized === 'definition' ||
                normalized === 'response') &&
            back === null
        ) {
            back = idx;
            recognizedAny = true;
        } else if ((normalized === 'hint' || normalized === 'clue') && hint === null) {
            hint = idx;
            recognizedAny = true;
        } else if (
            (normalized === 'explanation' ||
                normalized === 'notes' ||
                normalized === 'extra' ||
                normalized === 'rationale') &&
            explanation === null
        ) {
            explanation = idx;
            recognizedAny = true;
        } else if (
            (normalized === 'source_citation' ||
                normalized === 'source' ||
                normalized === 'citation' ||
                normalized === 'reference') &&
            sourceCitation === null
        ) {
            sourceCitation = idx;
            recognizedAny = true;
        } else if (normalized === 'tags' || normalized === 'tag') {
            recognizedAny = true;
        }
    }

    if (!recognizedAny || front === null || back === null) {
        return null;
    }

    return { front, back, hint, explanation, source_citation: sourceCitation };
}

export function parseTabularCards(raw: string, formatHint?: TabularFormat): ParsedTabularCard[] {
    const stripped = raw.replace(/^\uFEFF/, '');
    if (!stripped.trim()) {
        throw new Error('The CSV/TSV payload is empty.');
    }

    let directiveDelimiter: string | null = null;
    let ankiColumns: string[] | null = null;
    let ankiTagsCol: number | null = null;

    const lines = stripped.split(/\r?\n/);
    let bodyStartLine = 0;
    for (let i = 0; i < lines.length; i += 1) {
        const trimmed = lines[i].trim();
        if (!trimmed || trimmed.startsWith('#')) {
            if (trimmed.startsWith('#separator:')) {
                const sep = trimmed.slice('#separator:'.length).trim().toLowerCase();
                if (sep === 'tab' || sep === '\\t') directiveDelimiter = '\t';
                else if (sep === 'comma' || sep === ',') directiveDelimiter = ',';
                else if (sep === 'semicolon' || sep === ';') directiveDelimiter = ';';
            } else if (trimmed.startsWith('#columns:')) {
                ankiColumns = trimmed
                    .slice('#columns:'.length)
                    .split(',')
                    .map((c) => c.trim());
            } else if (trimmed.startsWith('#tags column:')) {
                const colNum = Number(trimmed.slice('#tags column:'.length).trim());
                if (Number.isInteger(colNum) && colNum >= 1) {
                    ankiTagsCol = colNum - 1;
                }
            }
            bodyStartLine = i + 1;
            continue;
        }
        break;
    }

    const body = lines.slice(bodyStartLine).join('\n');
    if (!body.trim()) {
        throw new Error('No flashcard rows were found.');
    }

    const delimiter =
        directiveDelimiter ??
        (formatHint === 'tsv' || formatHint === 'anki' ? '\t' : formatHint === 'csv' ? ',' : detectDelimiter(body));

    const rows = parseDelimitedRows(body, delimiter);
    if (rows.length === 0) {
        throw new Error('No flashcard rows were found.');
    }

    let mapping: ColumnMapping;
    let dataRows: string[][];
    const headerFromDirective = ankiColumns ? detectHeaderMapping(ankiColumns) : null;

    if (headerFromDirective) {
        mapping = headerFromDirective;
        dataRows = rows;
    } else {
        const headerFromFirstRow = detectHeaderMapping(rows[0]);
        if (headerFromFirstRow) {
            if (rows.length < 2) {
                throw new Error('CSV/TSV file contains a header row but no flashcard rows.');
            }
            mapping = headerFromFirstRow;
            dataRows = rows.slice(1);
        } else {
            if (rows[0].length < 2) {
                throw new Error('CSV/TSV rows must include at least two columns (front and back).');
            }
            if (delimiter === '\t' && (ankiTagsCol === 2 || rows[0].length === 3)) {
                mapping = { front: 0, back: 1, hint: null, explanation: null, source_citation: null };
            } else {
                mapping = {
                    front: 0,
                    back: 1,
                    hint: rows[0].length >= 3 ? 2 : null,
                    explanation: rows[0].length >= 4 ? 3 : null,
                    source_citation: rows[0].length >= 5 ? 4 : null,
                };
            }
            dataRows = rows;
        }
    }

    return dataRows.map((row, idx) => {
        const front = (row[mapping.front] ?? '').trim();
        const back = (row[mapping.back] ?? '').trim();
        if (!front) {
            throw new Error(`Row #${idx + 1} is missing a non-empty "front" column.`);
        }
        if (!back) {
            throw new Error(`Row #${idx + 1} is missing a non-empty "back" column.`);
        }
        const hint = mapping.hint !== null ? (row[mapping.hint] ?? '').trim() || null : null;
        const explanation = mapping.explanation !== null ? (row[mapping.explanation] ?? '').trim() || null : null;
        const sourceCitation =
            mapping.source_citation !== null ? (row[mapping.source_citation] ?? '').trim().slice(0, 120) || null : null;
        return {
            front,
            back,
            hint,
            explanation,
            source_citation: sourceCitation,
        };
    });
}

function escapeCell(raw: string, delimiter: string): string {
    if (!raw.includes(delimiter) && !raw.includes('"') && !raw.includes('\n') && !raw.includes('\r')) {
        return raw;
    }
    return `"${raw.replace(/"/g, '""')}"`;
}

function serializeDelimited(cards: TabularCardLike[], delimiter: string): string {
    const lines = [['front', 'back', 'hint', 'explanation', 'source_citation'].join(delimiter)];
    for (const card of cards) {
        lines.push(
            [
                escapeCell(card.front, delimiter),
                escapeCell(card.back, delimiter),
                escapeCell(card.hint ?? '', delimiter),
                escapeCell(card.explanation ?? '', delimiter),
                escapeCell(card.source_citation ?? '', delimiter),
            ].join(delimiter),
        );
    }
    return `${lines.join('\n')}\n`;
}

export function serializeCardsToCsv(cards: TabularCardLike[]): string {
    return serializeDelimited(cards, ',');
}

export function serializeCardsToTsv(cards: TabularCardLike[]): string {
    return serializeDelimited(cards, '\t');
}

export function serializeCardsToAnkiTsv(cards: TabularCardLike[], tagNames: string[] = []): string {
    const joinedTags = tagNames
        .map((tag) => tag.trim().replace(/\s+/g, '_'))
        .filter((tag) => tag.length > 0)
        .join(' ');
    const lines = ['#separator:tab', '#html:false', '#tags column:3'];
    for (const card of cards) {
        lines.push(
            [escapeCell(card.front, '\t'), escapeCell(card.back, '\t'), escapeCell(joinedTags, '\t')].join('\t'),
        );
    }
    return `${lines.join('\n')}\n`;
}
