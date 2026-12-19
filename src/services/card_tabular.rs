use laravel::prelude::Str;

use crate::models::{DeckTagBrief, Flashcard};
use crate::services::card_json::{MAX_IMPORT_CARDS, ParsedCardImport, TransferCard};

const MAX_FRONT_CHARS: usize = 2_000;
const MAX_BACK_CHARS: usize = 5_000;
const MAX_HINT_CHARS: usize = 1_000;
const MAX_EXPLANATION_CHARS: usize = 5_000;
const MAX_SOURCE_CITATION_CHARS: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabularFormat {
    Csv,
    Tsv,
    AnkiTsv,
}

impl TabularFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::AnkiTsv => "anki",
        }
    }

    pub fn import_source_label(self) -> &'static str {
        match self {
            Self::Csv => "csv-import",
            Self::Tsv | Self::AnkiTsv => "tsv-import",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Tsv | Self::AnkiTsv => "text/tab-separated-values; charset=utf-8",
        }
    }
}

pub fn export_filename(deck_title: &str, format: TabularFormat) -> String {
    let slug = deck_title.ascii().slug();
    let base = if slug.is_empty() { "deck" } else { slug.as_str() };
    match format {
        TabularFormat::Csv => format!("{base}-cards.csv"),
        TabularFormat::Tsv => format!("{base}-cards.tsv"),
        TabularFormat::AnkiTsv => format!("{base}-anki.tsv"),
    }
}

pub fn serialize_deck_csv(flashcards: &[Flashcard]) -> String {
    serialize_delimited(flashcards, ',')
}

pub fn serialize_deck_tsv(flashcards: &[Flashcard]) -> String {
    serialize_delimited(flashcards, '\t')
}

pub fn serialize_deck_anki_tsv(flashcards: &[Flashcard], deck_tags: &[DeckTagBrief]) -> String {
    let tag_list: String = deck_tags
        .iter()
        .map(|tag| tag.name.split_whitespace().collect::<Vec<_>>().join("_"))
        .filter(|tag| !tag.is_empty())
        .collect::<Vec<_>>()
        .join(" ");

    let mut out = String::from("#separator:tab\n#html:false\n#tags column:3\n");
    for card in flashcards {
        out.push_str(&escape_cell(&card.front, '\t'));
        out.push('\t');
        out.push_str(&escape_cell(&card.back, '\t'));
        out.push('\t');
        out.push_str(&escape_cell(&tag_list, '\t'));
        out.push('\n');
    }
    out
}

fn serialize_delimited(flashcards: &[Flashcard], delimiter: char) -> String {
    let mut out = String::new();
    let header = ["front", "back", "hint", "explanation", "source_citation"].join(&delimiter.to_string());
    out.push_str(&header);
    out.push('\n');

    for card in flashcards {
        let cells = [
            escape_cell(&card.front, delimiter),
            escape_cell(&card.back, delimiter),
            escape_cell(card.hint.as_deref().unwrap_or(""), delimiter),
            escape_cell(card.explanation.as_deref().unwrap_or(""), delimiter),
            escape_cell(card.source_citation.as_deref().unwrap_or(""), delimiter),
        ];
        out.push_str(&cells.join(&delimiter.to_string()));
        out.push('\n');
    }

    out
}

fn escape_cell(raw: &str, delimiter: char) -> String {
    let needs_quotes = raw.contains(delimiter) || raw.contains('"') || raw.contains('\n') || raw.contains('\r');
    if !needs_quotes {
        return raw.to_owned();
    }
    let escaped = raw.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

#[derive(Clone, Copy, Debug)]
struct ColumnMapping {
    front: usize,
    back: usize,
    hint: Option<usize>,
    explanation: Option<usize>,
    source_citation: Option<usize>,
}

pub fn parse_tabular_cards(raw: &str, format_hint: Option<TabularFormat>) -> Result<ParsedCardImport, String> {
    let stripped = raw.trim_start_matches('\u{feff}');
    if stripped.trim().is_empty() {
        return Err("The CSV/TSV payload is empty.".to_owned());
    }

    let mut directive_delimiter: Option<char> = None;
    let mut anki_columns: Option<Vec<String>> = None;
    let mut anki_tags_col: Option<usize> = None;
    let mut content_start_offset = 0usize;

    let mut offset = 0usize;
    for segment in stripped.split_inclusive('\n') {
        let line = segment.trim_end_matches(['\r', '\n']);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            if let Some(rest) = trimmed.strip_prefix("#separator:") {
                let sep = rest.trim().to_ascii_lowercase();
                directive_delimiter = match sep.as_str() {
                    "tab" | "\\t" => Some('\t'),
                    "comma" | "," => Some(','),
                    "semicolon" | ";" => Some(';'),
                    _ => directive_delimiter,
                };
            } else if let Some(rest) = trimmed.strip_prefix("#columns:") {
                let cols: Vec<String> = rest.split(',').map(|c| c.trim().to_owned()).collect();
                if !cols.is_empty() {
                    anki_columns = Some(cols);
                }
            } else if let Some(rest) = trimmed.strip_prefix("#tags column:")
                && let Ok(col_num) = rest.trim().parse::<usize>()
                && col_num >= 1
            {
                anki_tags_col = Some(col_num - 1);
            }
            offset += segment.len();
            content_start_offset = offset;
            continue;
        }
        break;
    }

    let body = &stripped[content_start_offset..];
    if body.trim().is_empty() {
        return Err("No flashcard rows were found after header directives.".to_owned());
    }

    let delimiter = directive_delimiter.unwrap_or_else(|| match format_hint {
        Some(TabularFormat::Tsv | TabularFormat::AnkiTsv) => '\t',
        Some(TabularFormat::Csv) => ',',
        None => detect_delimiter(body),
    });

    let rows = parse_delimited_rows(body, delimiter)?;
    if rows.is_empty() {
        return Err("No flashcard rows were found.".to_owned());
    }

    let (mapping, data_rows) = if let Some(header_cols) = anki_columns.as_deref() {
        if let Some(mapping) = detect_header_mapping(header_cols) {
            (mapping, &rows[..])
        } else {
            (
                default_positional_mapping(&rows[0], delimiter, anki_tags_col)?,
                &rows[..],
            )
        }
    } else if let Some(mapping) = detect_header_mapping(&rows[0]) {
        if rows.len() < 2 {
            return Err("CSV/TSV file contains a header row but no flashcard rows.".to_owned());
        }
        (mapping, &rows[1..])
    } else {
        (
            default_positional_mapping(&rows[0], delimiter, anki_tags_col)?,
            &rows[..],
        )
    };

    if data_rows.is_empty() {
        return Err("CSV/TSV file must contain at least one flashcard row.".to_owned());
    }
    if data_rows.len() > MAX_IMPORT_CARDS {
        return Err(format!("You can import at most {MAX_IMPORT_CARDS} cards at once."));
    }

    let mut cards = Vec::with_capacity(data_rows.len());
    for (idx, row) in data_rows.iter().enumerate() {
        let row_num = idx + 1;
        let front = cell_at(row, mapping.front)
            .ok_or_else(|| format!("Row #{row_num} is missing a non-empty \"front\" column."))?;
        if front.chars().count() > MAX_FRONT_CHARS {
            return Err(format!(
                "Row #{row_num} \"front\" exceeds the {MAX_FRONT_CHARS}-character limit."
            ));
        }

        let back = cell_at(row, mapping.back)
            .ok_or_else(|| format!("Row #{row_num} is missing a non-empty \"back\" column."))?;
        if back.chars().count() > MAX_BACK_CHARS {
            return Err(format!(
                "Row #{row_num} \"back\" exceeds the {MAX_BACK_CHARS}-character limit."
            ));
        }

        let hint = mapping.hint.and_then(|col| cell_at(row, col));
        if let Some(ref text) = hint
            && text.chars().count() > MAX_HINT_CHARS
        {
            return Err(format!(
                "Row #{row_num} \"hint\" exceeds the {MAX_HINT_CHARS}-character limit."
            ));
        }

        let explanation = mapping.explanation.and_then(|col| cell_at(row, col));
        if let Some(ref text) = explanation
            && text.chars().count() > MAX_EXPLANATION_CHARS
        {
            return Err(format!(
                "Row #{row_num} \"explanation\" exceeds the {MAX_EXPLANATION_CHARS}-character limit."
            ));
        }

        let source_citation = mapping
            .source_citation
            .and_then(|col| cell_at(row, col))
            .map(|s| s.chars().take(MAX_SOURCE_CITATION_CHARS).collect());

        cards.push(TransferCard {
            front,
            back,
            hint,
            explanation,
            source_citation,
        });
    }

    Ok(ParsedCardImport {
        deck_title: None,
        deck_description: None,
        cards,
        quiz_questions: Vec::new(),
    })
}

fn detect_delimiter(body: &str) -> char {
    let first_line = body.lines().find(|line| !line.trim().is_empty()).unwrap_or("");
    let tabs = count_unquoted(first_line, '\t');
    let commas = count_unquoted(first_line, ',');
    if tabs > 0 && tabs >= commas {
        '\t'
    } else if commas > 0 {
        ','
    } else {
        let semicolons = count_unquoted(first_line, ';');
        if semicolons > 0 { ';' } else { '\t' }
    }
}

fn count_unquoted(line: &str, target: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0usize;
    for ch in line.chars() {
        if ch == '"' {
            in_quotes = !in_quotes;
        } else if ch == target && !in_quotes {
            count += 1;
        }
    }
    count
}

fn parse_delimited_rows(input: &str, delimiter: char) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();
    let mut in_quotes = false;
    let mut cell_started_quoted = false;
    let mut at_cell_start = true;

    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current_cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current_cell.push(ch);
            }
            continue;
        }

        if at_cell_start && ch == '"' {
            in_quotes = true;
            cell_started_quoted = true;
            at_cell_start = false;
            continue;
        }

        if ch == delimiter {
            current_row.push(std::mem::take(&mut current_cell));
            at_cell_start = true;
            cell_started_quoted = false;
            continue;
        }

        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            current_row.push(std::mem::take(&mut current_cell));
            if !is_blank_row(&current_row) {
                rows.push(std::mem::take(&mut current_row));
            } else {
                current_row.clear();
            }
            at_cell_start = true;
            cell_started_quoted = false;
            continue;
        }

        if ch == '\n' {
            current_row.push(std::mem::take(&mut current_cell));
            if !is_blank_row(&current_row) {
                rows.push(std::mem::take(&mut current_row));
            } else {
                current_row.clear();
            }
            at_cell_start = true;
            cell_started_quoted = false;
            continue;
        }

        if !cell_started_quoted {
            at_cell_start = false;
        }
        current_cell.push(ch);
    }

    if in_quotes {
        return Err("Unterminated quoted field in CSV/TSV payload.".to_owned());
    }

    if !current_cell.is_empty() || !current_row.is_empty() {
        current_row.push(current_cell);
        if !is_blank_row(&current_row) {
            rows.push(current_row);
        }
    }

    Ok(rows)
}

fn is_blank_row(row: &[String]) -> bool {
    row.iter().all(|cell| cell.trim().is_empty())
}

fn detect_header_mapping(header: &[String]) -> Option<ColumnMapping> {
    let mut front = None;
    let mut back = None;
    let mut hint = None;
    let mut explanation = None;
    let mut source_citation = None;
    let mut recognized_any = false;

    for (idx, raw_col) in header.iter().enumerate() {
        let normalized = raw_col.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        match normalized.as_str() {
            "front" | "question" | "term" | "prompt" if front.is_none() => {
                front = Some(idx);
                recognized_any = true;
            }
            "back" | "answer" | "definition" | "response" if back.is_none() => {
                back = Some(idx);
                recognized_any = true;
            }
            "hint" | "clue" if hint.is_none() => {
                hint = Some(idx);
                recognized_any = true;
            }
            "explanation" | "notes" | "extra" | "rationale" if explanation.is_none() => {
                explanation = Some(idx);
                recognized_any = true;
            }
            "source_citation" | "source" | "citation" | "reference" if source_citation.is_none() => {
                source_citation = Some(idx);
                recognized_any = true;
            }
            "tags" | "tag" => {
                recognized_any = true;
            }
            _ => {}
        }
    }

    if !recognized_any {
        return None;
    }

    Some(ColumnMapping {
        front: front?,
        back: back?,
        hint,
        explanation,
        source_citation,
    })
}

fn default_positional_mapping(
    first_row: &[String],
    delimiter: char,
    anki_tags_col: Option<usize>,
) -> Result<ColumnMapping, String> {
    if first_row.len() < 2 {
        return Err(
            "CSV/TSV rows must include at least two columns (front and back), or a valid header row.".to_owned(),
        );
    }

    if delimiter == '\t' && (anki_tags_col == Some(2) || first_row.len() == 3) {
        return Ok(ColumnMapping {
            front: 0,
            back: 1,
            hint: None,
            explanation: None,
            source_citation: None,
        });
    }

    Ok(ColumnMapping {
        front: 0,
        back: 1,
        hint: (first_row.len() >= 3).then_some(2),
        explanation: (first_row.len() >= 4).then_some(3),
        source_citation: (first_row.len() >= 5).then_some(4),
    })
}

fn cell_at(row: &[String], index: usize) -> Option<String> {
    row.get(index).and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}
