use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read};

use laravel::storage;
use laravel::task;
use quick_xml::XmlVersion;
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::reader::Reader;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;
use zip::result::ZipError;

use crate::models::{Source, SourceKind};
use crate::services::ai::sha256_hex;

pub const DEFAULT_CHUNK_CHARS: usize = 2_800;
pub const DEFAULT_OVERLAP_CHARS: usize = 300;
pub const GEMINI_CHUNK_CHARS: usize = 7_500;
pub const GEMINI_OVERLAP_CHARS: usize = 300;
pub const GEMINI_LECTURE_CHUNK_CHARS: usize = 3_200;
pub const OLLAMA_LECTURE_CHUNK_CHARS: usize = 2_000;
pub const LECTURE_OVERLAP_CHARS: usize = 250;
pub const GEMINI_MAX_SECTIONS_PER_CHUNK: usize = 7;
pub const OLLAMA_MAX_SECTIONS_PER_CHUNK: usize = 5;
pub const MAX_VISUAL_PDF_PAGES: usize = 40;
pub const MAX_VISUAL_PDF_BYTES: u64 = 10 * 1024 * 1024;
const SPARSE_PDF_PAGE_CHARS: usize = 120;
const SYNC_TXT_MAX_BYTES: usize = 64 * 1024;
const MAX_STORED_FILE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_ZIP_ENTRIES: usize = 2_000;
const MAX_XML_ENTRY_BYTES: u64 = 16 * 1024 * 1024;
const MAX_TOTAL_XML_BYTES: u64 = 48 * 1024 * 1024;
const MAX_PPT_RECORD_DEPTH: usize = 64;

const OLE2_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const PPT_RECORD_MAIN_MASTER: u16 = 0x03F8;
const PPT_RECORD_TEXT_CHARS_ATOM: u16 = 0x0FA0;
const PPT_RECORD_TEXT_BYTES_ATOM: u16 = 0x0FA8;

#[derive(Debug, thiserror::Error)]
pub enum DocumentParseError {
    #[error("The study source has no readable content.")]
    EmptySource,

    #[error("Uploaded file path is missing for source #{0}.")]
    MissingStoragePath(u64),

    #[error("The uploaded file does not appear to be a valid PDF document.")]
    InvalidPdfSignature,

    #[error("Failed to extract text from PDF: {0}")]
    PdfExtraction(String),

    #[error("The uploaded file does not appear to be a valid DOCX document: {0}")]
    InvalidDocxArchive(String),

    #[error("The uploaded file does not appear to be a valid PPTX presentation: {0}")]
    InvalidPptxArchive(String),

    #[error("The uploaded file does not appear to be a valid PPT presentation.")]
    InvalidPptSignature,

    #[error("Failed to extract text from PPT presentation: {0}")]
    PptExtraction(String),

    #[error("The extracted document content exceeded the safety size limit.")]
    DocumentTooLarge,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TextChunk {
    pub index: usize,
    pub content: String,
    pub char_count: usize,
    #[serde(default)]
    pub page_range: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedPdf {
    pub text: String,
    pub page_count: u32,
    pub is_slide_deck: bool,
    pub sparse_pages: Vec<u32>,
    pub is_scanned: bool,
}

#[derive(Clone, Default)]
pub struct DocumentParserService;

impl DocumentParserService {
    pub fn new() -> Self {
        Self
    }

    pub async fn extract_text(&self, source: &Source) -> laravel::Result<String> {
        if source.kind == SourceKind::Paste {
            let raw = source.raw_text.as_deref().ok_or(DocumentParseError::EmptySource)?;
            let normalized = normalize_text(raw);
            if normalized.is_empty() {
                return Err(DocumentParseError::EmptySource.into());
            }
            return Ok(normalized);
        }

        if source.kind == SourceKind::Pdf {
            let (pdf, _, _) = self.extract_pdf(source).await?;
            if pdf.text.trim().is_empty() {
                return Err(DocumentParseError::EmptySource.into());
            }
            return Ok(pdf.text);
        }

        let path = source
            .storage_path
            .as_deref()
            .ok_or(DocumentParseError::MissingStoragePath(source.id))?;
        let bytes = storage::get_with_limit(path, MAX_STORED_FILE_BYTES).await?;
        let kind = source.kind;

        if kind == SourceKind::Txt && bytes.len() <= SYNC_TXT_MAX_BYTES {
            return Ok(self.extract_text_from_bytes(kind, &bytes)?);
        }

        let owned_bytes = bytes.to_vec();
        let service = self.clone();
        let extracted = task::spawn_blocking(move || service.extract_text_from_bytes(kind, &owned_bytes)).await??;
        Ok(extracted)
    }

    pub async fn extract_pdf(&self, source: &Source) -> laravel::Result<(ExtractedPdf, usize, String)> {
        let path = source
            .storage_path
            .as_deref()
            .ok_or(DocumentParseError::MissingStoragePath(source.id))?;
        let bytes = storage::get_with_limit(path, MAX_STORED_FILE_BYTES).await?;
        let byte_len = bytes.len();
        let owned_bytes = bytes.to_vec();
        let service = self.clone();
        let result = task::spawn_blocking(move || {
            let sha = sha256_hex(&owned_bytes);
            let extracted = service.extract_pdf_with_metadata(&owned_bytes)?;
            Ok::<_, DocumentParseError>((extracted, byte_len, sha))
        })
        .await??;
        Ok(result)
    }

    pub fn extract_pdf_with_metadata(&self, bytes: &[u8]) -> Result<ExtractedPdf, DocumentParseError> {
        if !bytes.starts_with(b"%PDF-") {
            return Err(DocumentParseError::InvalidPdfSignature);
        }

        if let Ok(raw_pages) = pdf_extract::extract_text_from_mem_by_pages(bytes)
            && !raw_pages.is_empty()
        {
            let page_count = raw_pages.len() as u32;
            let normalized_pages: Vec<String> = raw_pages.iter().map(|page| normalize_text(page)).collect();
            let non_empty_count = normalized_pages.iter().filter(|p| !p.is_empty()).count();
            let total_chars: usize = normalized_pages.iter().map(|p| p.chars().count()).sum();
            let avg_chars_per_non_empty_page = total_chars.checked_div(non_empty_count).unwrap_or(0);

            let is_slide_deck = page_count >= 4 && non_empty_count > 0 && avg_chars_per_non_empty_page <= 750;
            let is_scanned = non_empty_count == 0 || (page_count >= 2 && total_chars < (page_count as usize) * 25);

            let sparse_pages = if is_scanned {
                (1..=page_count).collect()
            } else if page_count == 1 {
                if total_chars < SPARSE_PDF_PAGE_CHARS {
                    vec![1]
                } else {
                    Vec::new()
                }
            } else {
                normalized_pages
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, page_text)| {
                        let page_num = idx as u32 + 1;
                        if page_num > 1 && page_num < page_count && page_text.chars().count() < SPARSE_PDF_PAGE_CHARS {
                            Some(page_num)
                        } else {
                            None
                        }
                    })
                    .collect()
            };

            let text = if page_count == 1 {
                normalized_pages.into_iter().next().unwrap_or_default()
            } else {
                let prefix = if is_slide_deck { "Slide" } else { "Page" };
                normalized_pages
                    .into_iter()
                    .enumerate()
                    .filter(|(_, page_text)| !page_text.is_empty())
                    .map(|(idx, page_text)| format!("{prefix} {}:\n{page_text}", idx + 1))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            };

            return Ok(ExtractedPdf {
                text,
                page_count,
                is_slide_deck,
                sparse_pages,
                is_scanned,
            });
        }

        let raw = pdf_extract::extract_text_from_mem(bytes)
            .map_err(|err| DocumentParseError::PdfExtraction(err.to_string()))?;
        let normalized = normalize_text(&raw);
        let is_scanned = normalized.is_empty();

        Ok(ExtractedPdf {
            text: normalized,
            page_count: 1,
            is_slide_deck: false,
            sparse_pages: if is_scanned { vec![1] } else { Vec::new() },
            is_scanned,
        })
    }

    pub fn extract_text_from_bytes(&self, kind: SourceKind, bytes: &[u8]) -> Result<String, DocumentParseError> {
        if kind == SourceKind::Pdf {
            let pdf = self.extract_pdf_with_metadata(bytes)?;
            if pdf.text.trim().is_empty() {
                return Err(DocumentParseError::EmptySource);
            }
            return Ok(pdf.text);
        }

        let raw = match kind {
            SourceKind::Paste | SourceKind::Image | SourceKind::Pdf => return Err(DocumentParseError::EmptySource),
            SourceKind::Txt => String::from_utf8_lossy(bytes).into_owned(),
            SourceKind::Docx => extract_docx_text(bytes)?,
            SourceKind::Pptx => extract_pptx_text(bytes)?,
            SourceKind::Ppt => extract_ppt_text(bytes)?,
        };

        let normalized = normalize_text(&raw);
        if normalized.is_empty() {
            return Err(DocumentParseError::EmptySource);
        }

        Ok(normalized)
    }

    pub fn has_slide_or_page_sections(text: &str) -> bool {
        text.lines()
            .filter(|line| parse_section_marker_line(line.trim()).is_some())
            .count()
            >= 4
    }

    pub fn build_page_range_chunks(total_pages: u32, pages_per_chunk: usize) -> Vec<TextChunk> {
        if total_pages == 0 {
            return Vec::new();
        }
        let step = pages_per_chunk.max(1) as u32;
        let num_chunks = total_pages.div_ceil(step);
        let balanced = total_pages.div_ceil(num_chunks);

        let mut chunks = Vec::new();
        let mut start = 1u32;
        while start <= total_pages {
            let end = (start + balanced - 1).min(total_pages);
            let content = if start == end {
                format!("Page {start}")
            } else {
                format!("Pages {start}-{end}")
            };
            chunks.push(TextChunk {
                index: chunks.len(),
                char_count: content.chars().count(),
                content,
                page_range: Some((start, end)),
            });
            start = end + 1;
        }
        chunks
    }

    pub fn chunk_document_text(
        &self,
        normalized: &str,
        max_chars: usize,
        overlap_chars: usize,
        max_sections_per_chunk: Option<usize>,
    ) -> Vec<TextChunk> {
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }

        if let Some(max_sections) = max_sections_per_chunk.filter(|&n| n >= 1) {
            let sections = split_into_page_sections(trimmed);
            if sections.len() >= 2 {
                let max_chars = max_chars.max(400);
                let num_chunks = sections.len().div_ceil(max_sections);
                let target_per_chunk = sections.len().div_ceil(num_chunks);

                let mut chunks = Vec::new();
                let mut i = 0usize;

                while i < sections.len() {
                    let first_page = sections[i].0;
                    let mut last_page = sections[i].0;
                    let mut group_text = sections[i].1.clone();
                    let mut count = 1usize;
                    i += 1;

                    while i < sections.len() && count < target_per_chunk {
                        let next_len = sections[i].1.chars().count();
                        let curr_len = group_text.chars().count();
                        if curr_len + 2 + next_len > max_chars {
                            break;
                        }
                        group_text.push_str("\n\n");
                        group_text.push_str(&sections[i].1);
                        last_page = sections[i].0;
                        count += 1;
                        i += 1;
                    }

                    let group_char_count = group_text.chars().count();
                    if group_char_count > max_chars && count == 1 {
                        for mut sub in self.chunk_normalized_text(&group_text, max_chars, overlap_chars) {
                            sub.index = chunks.len();
                            sub.page_range = Some((first_page, last_page));
                            chunks.push(sub);
                        }
                    } else {
                        chunks.push(TextChunk {
                            index: chunks.len(),
                            char_count: group_char_count,
                            content: group_text,
                            page_range: Some((first_page, last_page)),
                        });
                    }
                }

                return chunks;
            }
        }

        self.chunk_normalized_text(trimmed, max_chars, overlap_chars)
    }

    pub fn chunk_quiz_bank_text(&self, normalized: &str, max_chars: usize) -> Vec<TextChunk> {
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }

        let blocks = split_into_quiz_question_blocks(trimmed);
        if blocks.len() < 2 {
            return self.chunk_normalized_text(trimmed, max_chars, DEFAULT_OVERLAP_CHARS);
        }

        let max_chars = max_chars.max(400);
        let mut chunks = Vec::new();
        let mut current = String::new();

        for block in blocks {
            let block_len = block.chars().count();
            if current.is_empty() {
                if block_len > max_chars {
                    for mut sub in self.chunk_normalized_text(&block, max_chars, 0) {
                        sub.index = chunks.len();
                        chunks.push(sub);
                    }
                } else {
                    current = block;
                }
                continue;
            }

            let current_len = current.chars().count();
            if current_len + 2 + block_len <= max_chars {
                current.push_str("\n\n");
                current.push_str(&block);
            } else {
                chunks.push(TextChunk {
                    index: chunks.len(),
                    char_count: current_len,
                    page_range: extract_page_range_from_text(&current),
                    content: std::mem::take(&mut current),
                });
                if block_len > max_chars {
                    for mut sub in self.chunk_normalized_text(&block, max_chars, 0) {
                        sub.index = chunks.len();
                        sub.page_range = extract_page_range_from_text(&sub.content);
                        chunks.push(sub);
                    }
                } else {
                    current = block;
                }
            }
        }

        if !current.is_empty() {
            chunks.push(TextChunk {
                index: chunks.len(),
                char_count: current.chars().count(),
                page_range: extract_page_range_from_text(&current),
                content: current,
            });
        }

        chunks
    }

    pub fn chunk_text(&self, text: &str, max_chars: usize, overlap_chars: usize) -> Vec<TextChunk> {
        let normalized = normalize_text(text);
        self.chunk_normalized_text(&normalized, max_chars, overlap_chars)
    }

    pub fn chunk_normalized_text(&self, normalized: &str, max_chars: usize, overlap_chars: usize) -> Vec<TextChunk> {
        let normalized = normalized.trim();
        if normalized.is_empty() {
            return Vec::new();
        }

        let max_chars = max_chars.max(400);
        let overlap_chars = overlap_chars.min(max_chars / 3);
        let total_bytes = normalized.len();

        let mut chunks = Vec::new();
        let mut start_byte = 0usize;

        while start_byte < total_bytes {
            let mut hard_end_byte = total_bytes;
            let mut char_count = 0usize;

            for (offset, _) in normalized[start_byte..].char_indices() {
                if char_count == max_chars {
                    hard_end_byte = start_byte + offset;
                    break;
                }
                char_count += 1;
            }

            if start_byte == 0 && hard_end_byte == total_bytes {
                return vec![TextChunk {
                    index: 0,
                    char_count,
                    content: normalized.to_owned(),
                    page_range: extract_page_range_from_text(normalized),
                }];
            }

            let mut end_byte = hard_end_byte;
            if hard_end_byte < total_bytes {
                let window = &normalized[start_byte..hard_end_byte];
                if let Some(split_byte_rel) = find_preferred_split(window)
                    && window[..split_byte_rel].chars().count() > max_chars / 3
                {
                    end_byte = start_byte + split_byte_rel;
                }
            }

            let piece = normalized[start_byte..end_byte].trim();
            if !piece.is_empty() {
                chunks.push(TextChunk {
                    index: chunks.len(),
                    char_count: piece.chars().count(),
                    content: piece.to_owned(),
                    page_range: extract_page_range_from_text(piece),
                });
            }

            if end_byte >= total_bytes {
                break;
            }

            let raw_next_start = if overlap_chars == 0 {
                end_byte
            } else {
                normalized[start_byte..end_byte]
                    .char_indices()
                    .rev()
                    .nth(overlap_chars - 1)
                    .map(|(rel, _)| start_byte + rel)
                    .unwrap_or(end_byte)
            };

            let next_start_byte = if overlap_chars > 0 && raw_next_start < end_byte {
                snap_overlap_start(normalized, raw_next_start, end_byte)
            } else {
                raw_next_start
            };

            start_byte = if next_start_byte <= start_byte {
                end_byte
            } else {
                next_start_byte
            };
        }

        chunks
    }
}

fn snap_overlap_start(text: &str, raw_start: usize, end_byte: usize) -> usize {
    if raw_start >= end_byte {
        return end_byte;
    }
    let slice = &text[raw_start..end_byte];
    let max_snap = slice.len() / 2;

    if let Some(rel) = slice.find("\n\n")
        && rel <= max_snap
    {
        let candidate = raw_start + rel + 2;
        if candidate < end_byte {
            return candidate;
        }
    }
    if let Some(rel) = slice.find('\n')
        && rel <= max_snap
    {
        let candidate = raw_start + rel + 1;
        if candidate < end_byte {
            return candidate;
        }
    }
    raw_start
}

fn split_into_quiz_question_blocks(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }

    let mut option_letters: Vec<Option<char>> = vec![None; lines.len()];
    let mut is_answer_line = vec![false; lines.len()];
    let mut is_numbered_stem = vec![false; lines.len()];

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        option_letters[idx] = parse_quiz_option_letter(trimmed);
        is_answer_line[idx] = is_quiz_answer_prefix(trimmed);
        is_numbered_stem[idx] = is_quiz_numbered_stem_line(trimmed);
    }

    let mut is_confirmed_option = vec![false; lines.len()];
    for idx in 0..lines.len() {
        if let Some(letter) = option_letters[idx] {
            let start = idx.saturating_sub(7);
            let end = (idx + 8).min(lines.len());
            let mut distinct = HashSet::new();
            distinct.insert(letter);
            for letter_opt in option_letters[start..end].iter().flatten() {
                distinct.insert(*letter_opt);
            }
            if distinct.len() >= 2 {
                is_confirmed_option[idx] = true;
            }
        }
    }

    // Collect (start_line, end_line_exclusive) spans for every option group + its stem/answer/explanation.
    let mut raw_spans: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;
    let mut floor_line = 0usize;

    while idx < lines.len() {
        if is_confirmed_option[idx] {
            // Walk backward up to 4 non-empty lines to include the question stem (and any immediately preceding section heading).
            let mut stem_start = idx;
            let mut back = idx;
            let mut stem_lines_seen = 0usize;
            while back > floor_line {
                let prev = back - 1;
                let prev_trimmed = lines[prev].trim();
                if prev_trimmed.is_empty() {
                    if stem_lines_seen > 0 {
                        // Allow at most 1 blank line between a multi-line stem or section header and stem.
                        if prev > floor_line && !lines[prev - 1].trim().is_empty() {
                            back = prev;
                            continue;
                        }
                        break;
                    }
                    back = prev;
                    continue;
                }
                if is_confirmed_option[prev] || is_answer_line[prev] || is_quiz_explanation_prefix(prev_trimmed) {
                    break;
                }
                if is_quiz_section_marker(prev_trimmed) {
                    stem_start = prev;
                    break;
                }
                stem_start = prev;
                stem_lines_seen += 1;
                back = prev;
                if stem_lines_seen >= 4 {
                    break;
                }
            }

            // Advance forward through all options in this group (allowing blank lines between options).
            let mut group_end = idx + 1;
            while group_end < lines.len() {
                let t = lines[group_end].trim();
                if is_confirmed_option[group_end] {
                    group_end += 1;
                } else if t.is_empty() {
                    // Include blank line only if another confirmed option or answer/explanation follows immediately.
                    let mut peek = group_end + 1;
                    while peek < lines.len() && lines[peek].trim().is_empty() {
                        peek += 1;
                    }
                    if peek < lines.len()
                        && (is_confirmed_option[peek]
                            || is_answer_line[peek]
                            || is_quiz_explanation_prefix(lines[peek].trim()))
                    {
                        group_end = peek;
                    } else {
                        break;
                    }
                } else if is_answer_line[group_end] {
                    group_end += 1;
                } else if is_quiz_explanation_prefix(t) {
                    group_end += 1;
                    while group_end < lines.len() {
                        let exp_t = lines[group_end].trim();
                        if exp_t.is_empty()
                            || is_confirmed_option[group_end]
                            || is_numbered_stem[group_end]
                            || is_quiz_section_marker(exp_t)
                        {
                            break;
                        }
                        group_end += 1;
                    }
                } else {
                    break;
                }
            }

            raw_spans.push((stem_start, group_end));
            floor_line = group_end;
            idx = group_end;
            continue;
        }
        idx += 1;
    }

    // Fallback: if no option groups were found, split at numbered stems (`1. `, `Q1.`, `Question 1:`).
    if raw_spans.is_empty() {
        let mut numbered_starts: Vec<usize> = (0..lines.len()).filter(|&i| is_numbered_stem[i]).collect();
        if numbered_starts.len() < 2 {
            return Vec::new();
        }
        numbered_starts.push(lines.len());
        return numbered_starts
            .windows(2)
            .filter_map(|w| {
                let chunk = lines[w[0]..w[1]].join("\n").trim().to_owned();
                if chunk.is_empty() { None } else { Some(chunk) }
            })
            .collect();
    }

    let mut blocks = Vec::with_capacity(raw_spans.len());
    for (pos, &(start, end)) in raw_spans.iter().enumerate() {
        let actual_start = if pos == 0 && start > 0 { 0 } else { start };
        let block = lines[actual_start..end]
            .iter()
            .map(|l| l.trim())
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_owned();
        if !block.is_empty() {
            blocks.push(block);
        }
    }

    blocks
}

fn parse_quiz_option_letter(line: &str) -> Option<char> {
    let trimmed = line.trim_start();
    if let Some(after_paren) = trimmed.strip_prefix('(') {
        let mut chars = after_paren.chars();
        let letter = chars.next()?;
        if matches!(letter, 'A'..='F' | 'a'..='f')
            && chars.next() == Some(')')
            && chars.next().is_some_and(char::is_whitespace)
        {
            return Some(letter.to_ascii_uppercase());
        }
        return None;
    }

    let mut chars = trimmed.chars();
    let letter = chars.next()?;
    if !matches!(letter, 'A'..='F' | 'a'..='f') {
        return None;
    }
    let delim = chars.next()?;
    if !matches!(delim, '.' | ')') {
        return None;
    }
    if !chars.next().is_some_and(char::is_whitespace) {
        return None;
    }

    Some(letter.to_ascii_uppercase())
}

fn is_quiz_answer_prefix(line: &str) -> bool {
    let lower = line.trim_start().to_ascii_lowercase();
    ["answer:", "ans:", "correct answer:", "correct option:", "key:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_quiz_explanation_prefix(line: &str) -> bool {
    let lower = line.trim_start().to_ascii_lowercase();
    ["explanation:", "rationale:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_quiz_numbered_stem_line(line: &str) -> bool {
    let trimmed = line.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("question ")
        && lower["question ".len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit())
    {
        return true;
    }
    let after_q = if matches!(trimmed.chars().next(), Some('q' | 'Q')) {
        &trimmed[1..]
    } else {
        trimmed
    };
    let digit_len = after_q.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 {
        return false;
    }
    let rest = &after_q[digit_len..];
    rest.chars().next().is_some_and(|c| matches!(c, '.' | ')' | ':'))
        && rest[1..].chars().next().is_some_and(char::is_whitespace)
}

fn is_quiz_section_marker(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.chars().count() > 80 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with('#')
        || lower.starts_with("part ")
        || lower.starts_with("section ")
        || lower == "quiz"
        || lower.starts_with("multiple choice")
    {
        return true;
    }
    // Roman numeral exam headings like `I. Digital System Design Concepts`, `IV. Design Tools`
    if let Some((prefix, rest)) = trimmed.split_once(". ") {
        let is_roman =
            !prefix.is_empty() && prefix.len() <= 5 && prefix.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | 'L'));
        if is_roman && !rest.trim().is_empty() {
            return true;
        }
    }
    false
}

fn extract_page_range_from_text(text: &str) -> Option<(u32, u32)> {
    let mut min_page: Option<u32> = None;
    let mut max_page: Option<u32> = None;

    for line in text.lines() {
        if let Some(page) = parse_section_marker_line(line.trim()) {
            min_page = Some(min_page.map_or(page, |prev| prev.min(page)));
            max_page = Some(max_page.map_or(page, |prev| prev.max(page)));
        }
    }

    min_page.zip(max_page)
}

fn parse_section_marker_line(line: &str) -> Option<u32> {
    let lower = line.to_ascii_lowercase();
    let rest = lower.strip_prefix("slide ").or_else(|| lower.strip_prefix("page "))?;
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    let after_digits = rest[digits_len..].trim_start();
    if !after_digits.starts_with(':') {
        return None;
    }
    rest[..digits_len].parse::<u32>().ok()
}

fn split_into_page_sections(text: &str) -> Vec<(u32, String)> {
    let mut sections: Vec<(u32, String)> = Vec::new();
    let mut current_page: Option<u32> = None;
    let mut current_buf = String::new();
    let mut preamble = String::new();

    for raw_line in text.split('\n') {
        let trimmed = raw_line.trim();
        if let Some(page_num) = parse_section_marker_line(trimmed) {
            if let Some(prev_page) = current_page.take() {
                let block = current_buf.trim().to_owned();
                if !block.is_empty() {
                    sections.push((prev_page, block));
                }
                current_buf.clear();
            } else if !preamble.trim().is_empty() {
                current_buf.push_str(preamble.trim());
                current_buf.push('\n');
                preamble.clear();
            }
            current_page = Some(page_num);
            current_buf.push_str(raw_line);
        } else if current_page.is_some() {
            current_buf.push('\n');
            current_buf.push_str(raw_line);
        } else {
            if !preamble.is_empty() {
                preamble.push('\n');
            }
            preamble.push_str(raw_line);
        }
    }

    if let Some(last_page) = current_page {
        let block = current_buf.trim().to_owned();
        if !block.is_empty() {
            sections.push((last_page, block));
        }
    }

    sections
}

#[derive(Default)]
struct TableFrame {
    rows: Vec<String>,
    current_row: Vec<String>,
    current_cell: String,
    in_cell: bool,
}

#[derive(Default)]
struct StructuredTextBuilder {
    out: String,
    table_stack: Vec<TableFrame>,
    paragraph_buf: String,
    in_paragraph: bool,
    in_text: bool,
}

impl StructuredTextBuilder {
    fn start_table(&mut self) {
        self.table_stack.push(TableFrame::default());
    }

    fn start_row(&mut self) {
        if let Some(frame) = self.table_stack.last_mut() {
            frame.current_row.clear();
        }
    }

    fn start_cell(&mut self) {
        if let Some(frame) = self.table_stack.last_mut() {
            frame.in_cell = true;
            frame.current_cell.clear();
        }
    }

    fn start_paragraph(&mut self) {
        self.in_paragraph = true;
        self.paragraph_buf.clear();
    }

    fn push_str(&mut self, text: &str) {
        if self.in_paragraph && self.in_text {
            self.paragraph_buf.push_str(text);
        }
    }

    fn push_char(&mut self, ch: char) {
        if self.in_paragraph && self.in_text {
            self.paragraph_buf.push(ch);
        }
    }

    fn push_tab(&mut self) {
        if self.in_paragraph {
            self.paragraph_buf.push(' ');
        }
    }

    fn push_break(&mut self) {
        if !self.in_paragraph {
            return;
        }
        if self.table_stack.last().is_some_and(|frame| frame.in_cell) {
            self.paragraph_buf.push(' ');
        } else {
            self.paragraph_buf.push('\n');
        }
    }

    fn push_hyphen(&mut self) {
        if self.in_paragraph {
            self.paragraph_buf.push('-');
        }
    }

    fn end_paragraph(&mut self) {
        let para = self.paragraph_buf.trim();
        if !para.is_empty() {
            if let Some(frame) = self.table_stack.last_mut()
                && frame.in_cell
            {
                if !frame.current_cell.is_empty() && !frame.current_cell.ends_with(' ') {
                    frame.current_cell.push(' ');
                }
                frame.current_cell.push_str(para);
            } else {
                if !self.out.is_empty() {
                    self.out.push_str("\n\n");
                }
                self.out.push_str(para);
            }
        }
        self.paragraph_buf.clear();
        self.in_paragraph = false;
        self.in_text = false;
    }

    fn end_cell(&mut self) {
        if let Some(frame) = self.table_stack.last_mut()
            && frame.in_cell
        {
            frame.current_row.push(frame.current_cell.trim().to_owned());
            frame.current_cell.clear();
            frame.in_cell = false;
        }
    }

    fn end_row(&mut self) {
        if let Some(frame) = self.table_stack.last_mut() {
            if frame.current_row.iter().any(|cell| !cell.is_empty()) {
                frame.rows.push(frame.current_row.join(" | "));
            }
            frame.current_row.clear();
        }
    }

    fn end_table(&mut self) {
        if let Some(frame) = self.table_stack.pop()
            && !frame.rows.is_empty()
        {
            if let Some(parent) = self.table_stack.last_mut()
                && parent.in_cell
            {
                if !parent.current_cell.is_empty() {
                    parent.current_cell.push_str("; ");
                }
                parent.current_cell.push_str(&frame.rows.join("; "));
            } else {
                if !self.out.is_empty() {
                    self.out.push_str("\n\n");
                }
                self.out.push_str(&frame.rows.join("\n"));
            }
        }
    }
}

fn open_office_zip(
    bytes: &[u8],
    map_err: fn(String) -> DocumentParseError,
) -> Result<ZipArchive<Cursor<&[u8]>>, DocumentParseError> {
    let archive = ZipArchive::new(Cursor::new(bytes)).map_err(|err| map_err(err.to_string()))?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(DocumentParseError::DocumentTooLarge);
    }
    Ok(archive)
}

fn read_zip_entry_string(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    total_bytes: &mut u64,
    map_err: fn(String) -> DocumentParseError,
) -> Result<Option<String>, DocumentParseError> {
    let entry = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(err) => return Err(map_err(err.to_string())),
    };

    let mut buf = Vec::new();
    entry
        .take(MAX_XML_ENTRY_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|err| map_err(err.to_string()))?;

    let read_len = buf.len() as u64;
    if read_len > MAX_XML_ENTRY_BYTES {
        return Err(DocumentParseError::DocumentTooLarge);
    }

    *total_bytes = total_bytes.saturating_add(read_len);
    if *total_bytes > MAX_TOTAL_XML_BYTES {
        return Err(DocumentParseError::DocumentTooLarge);
    }

    let text = String::from_utf8(buf).unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
    Ok(Some(text))
}

fn resolve_zip_path(base_dir: &str, target: &str) -> String {
    let normalized_target = target.replace('\\', "/");
    let mut segments: Vec<&str> = if normalized_target.starts_with('/') {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };

    for part in normalized_target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }

    segments.join("/")
}

fn attr_value(element: &BytesStart<'_>, local_name: &str) -> Option<String> {
    for attr in element.attributes().flatten() {
        if attr.key.local_name().into_inner() == local_name
            && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
        {
            return Some(val.into_owned());
        }
    }
    None
}

fn push_general_ref(builder: &mut StructuredTextBuilder, entity: &BytesRef<'_>) {
    if let Ok(Some(ch)) = entity.resolve_char_ref() {
        builder.push_char(ch);
        return;
    }
    if let Some(resolved) = resolve_xml_entity(entity.as_ref()) {
        builder.push_str(resolved);
    }
}

fn extract_docx_text(bytes: &[u8]) -> Result<String, DocumentParseError> {
    let mut archive = open_office_zip(bytes, DocumentParseError::InvalidDocxArchive)?;
    let mut total_bytes = 0u64;

    let doc_xml = read_zip_entry_string(
        &mut archive,
        "word/document.xml",
        &mut total_bytes,
        DocumentParseError::InvalidDocxArchive,
    )?
    .ok_or_else(|| DocumentParseError::InvalidDocxArchive("Missing word/document.xml".to_owned()))?;

    let mut sections = Vec::new();
    let main_text = parse_docx_xml(&doc_xml, None)?;
    if !main_text.is_empty() {
        sections.push(main_text);
    }

    let mut notes = Vec::new();
    for (entry_name, note_tag) in [("word/footnotes.xml", "footnote"), ("word/endnotes.xml", "endnote")] {
        if let Some(notes_xml) = read_zip_entry_string(
            &mut archive,
            entry_name,
            &mut total_bytes,
            DocumentParseError::InvalidDocxArchive,
        )? {
            let parsed_notes = parse_docx_xml(&notes_xml, Some(note_tag))?;
            if !parsed_notes.is_empty() {
                notes.push(parsed_notes);
            }
        }
    }

    if !notes.is_empty() {
        sections.push(format!("Notes:\n{}", notes.join("\n\n")));
    }

    Ok(sections.join("\n\n"))
}

fn parse_docx_xml(xml: &str, note_tag: Option<&str>) -> Result<String, DocumentParseError> {
    let mut reader = Reader::from_str(xml);
    let mut builder = StructuredTextBuilder::default();
    let mut in_note = note_tag.is_none();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().into_inner();
                if note_tag == Some(name) {
                    let is_separator = matches!(
                        attr_value(&e, "type").as_deref(),
                        Some("separator" | "continuationSeparator" | "continuationNotice")
                    );
                    in_note = !is_separator;
                    continue;
                }
                if !in_note {
                    continue;
                }

                match name {
                    "tbl" => builder.start_table(),
                    "tr" => builder.start_row(),
                    "tc" => builder.start_cell(),
                    "p" => builder.start_paragraph(),
                    "t" => builder.in_text = true,
                    "tab" => builder.push_tab(),
                    "br" | "cr" => builder.push_break(),
                    "noBreakHyphen" => builder.push_hyphen(),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if !in_note {
                    continue;
                }
                match e.local_name().into_inner() {
                    "tab" => builder.push_tab(),
                    "br" | "cr" => builder.push_break(),
                    "noBreakHyphen" => builder.push_hyphen(),
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().into_inner();
                if note_tag == Some(name) {
                    in_note = false;
                    continue;
                }
                if !in_note {
                    continue;
                }

                match name {
                    "t" => builder.in_text = false,
                    "p" => builder.end_paragraph(),
                    "tc" => builder.end_cell(),
                    "tr" => builder.end_row(),
                    "tbl" => builder.end_table(),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if in_note && builder.in_text => {
                builder.push_str(&e.xml10_content());
            }
            Ok(Event::CData(e)) if in_note && builder.in_text => {
                builder.push_str(&e.xml10_content());
            }
            Ok(Event::GeneralRef(e)) if in_note && builder.in_text => {
                push_general_ref(&mut builder, &e);
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(DocumentParseError::InvalidDocxArchive(err.to_string()));
            }
            _ => {}
        }
    }

    Ok(builder.out)
}

fn extract_pptx_text(bytes: &[u8]) -> Result<String, DocumentParseError> {
    let mut archive = open_office_zip(bytes, DocumentParseError::InvalidPptxArchive)?;
    let mut total_bytes = 0u64;

    let slide_paths = resolve_pptx_slide_paths(&mut archive, &mut total_bytes)?;
    if slide_paths.is_empty() {
        return Err(DocumentParseError::InvalidPptxArchive(
            "No slides found in presentation".to_owned(),
        ));
    }

    let mut sections = Vec::new();
    for (idx, slide_path) in slide_paths.iter().enumerate() {
        let Some(slide_xml) = read_zip_entry_string(
            &mut archive,
            slide_path,
            &mut total_bytes,
            DocumentParseError::InvalidPptxArchive,
        )?
        else {
            continue;
        };

        let slide_text = parse_drawingml_xml(&slide_xml, false)?;
        let notes_text = extract_slide_notes_text(&mut archive, slide_path, &mut total_bytes)?;

        match (slide_text.is_empty(), notes_text.is_empty()) {
            (false, false) => sections.push(format!(
                "Slide {}:\n{}\n\nSpeaker Notes:\n{}",
                idx + 1,
                slide_text,
                notes_text
            )),
            (false, true) => sections.push(format!("Slide {}:\n{}", idx + 1, slide_text)),
            (true, false) => sections.push(format!("Slide {}:\nSpeaker Notes:\n{}", idx + 1, notes_text)),
            (true, true) => {}
        }
    }

    Ok(sections.join("\n\n"))
}

fn resolve_pptx_slide_paths(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    total_bytes: &mut u64,
) -> Result<Vec<String>, DocumentParseError> {
    let mut ordered = Vec::new();

    let pres_rels_xml = read_zip_entry_string(
        archive,
        "ppt/_rels/presentation.xml.rels",
        total_bytes,
        DocumentParseError::InvalidPptxArchive,
    )?;
    let pres_xml = read_zip_entry_string(
        archive,
        "ppt/presentation.xml",
        total_bytes,
        DocumentParseError::InvalidPptxArchive,
    )?;

    if let (Some(rels_xml), Some(pres_xml)) = (pres_rels_xml, pres_xml) {
        let rels = parse_relationships(&rels_xml, "ppt/", DocumentParseError::InvalidPptxArchive)?;
        let slide_rel_ids = parse_presentation_slide_ids(&pres_xml)?;
        let mut seen = HashSet::new();

        for rel_id in slide_rel_ids {
            if let Some(entry) = rels.get(&rel_id)
                && (entry.rel_type.ends_with("/slide") || entry.target.contains("slides/slide"))
                && seen.insert(entry.target.clone())
            {
                ordered.push(entry.target.clone());
            }
        }
    }

    if !ordered.is_empty() {
        return Ok(ordered);
    }

    let mut fallback: Vec<(u32, String)> = archive
        .file_names()
        .filter_map(|name| name.ok())
        .filter_map(|name| {
            let num_str = name.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
            let num = num_str.parse::<u32>().ok()?;
            Some((num, name.into_owned()))
        })
        .collect();

    fallback.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(fallback.into_iter().map(|(_, path)| path).collect())
}

struct RelationshipEntry {
    rel_type: String,
    target: String,
}

fn parse_relationships(
    xml: &str,
    base_dir: &str,
    map_err: fn(String) -> DocumentParseError,
) -> Result<HashMap<String, RelationshipEntry>, DocumentParseError> {
    let mut reader = Reader::from_str(xml);
    let mut rels = HashMap::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) if e.local_name().into_inner() == "Relationship" => {
                if let (Some(id), Some(target)) = (attr_value(&e, "Id"), attr_value(&e, "Target")) {
                    let rel_type = attr_value(&e, "Type").unwrap_or_default();
                    let resolved = resolve_zip_path(base_dir, &target);
                    rels.insert(
                        id,
                        RelationshipEntry {
                            rel_type,
                            target: resolved,
                        },
                    );
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(map_err(err.to_string())),
            _ => {}
        }
    }

    Ok(rels)
}

fn parse_presentation_slide_ids(xml: &str) -> Result<Vec<String>, DocumentParseError> {
    let mut reader = Reader::from_str(xml);
    let mut ids = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) if e.local_name().into_inner() == "sldId" => {
                // `<p:sldId id="256" r:id="rId2"/>` carries both `id` and `r:id`; only `r:id` maps to rels.
                for attr in e.attributes().flatten() {
                    if attr.key.prefix().is_some_and(|p| p.into_inner() == "r")
                        && attr.key.local_name().into_inner() == "id"
                        && let Ok(val) = attr.normalized_value(XmlVersion::Implicit1_0)
                    {
                        ids.push(val.into_owned());
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(err) => return Err(DocumentParseError::InvalidPptxArchive(err.to_string())),
            _ => {}
        }
    }

    Ok(ids)
}

fn extract_slide_notes_text(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    slide_path: &str,
    total_bytes: &mut u64,
) -> Result<String, DocumentParseError> {
    let (base_dir, filename) = match slide_path.rsplit_once('/') {
        Some((dir, file)) => (format!("{dir}/"), file),
        None => (String::new(), slide_path),
    };
    let rels_path = format!("{base_dir}_rels/{filename}.rels");

    let Some(rels_xml) =
        read_zip_entry_string(archive, &rels_path, total_bytes, DocumentParseError::InvalidPptxArchive)?
    else {
        return Ok(String::new());
    };

    let rels = parse_relationships(&rels_xml, &base_dir, DocumentParseError::InvalidPptxArchive)?;
    let Some(notes_entry) = rels
        .values()
        .find(|entry| entry.rel_type.ends_with("/notesSlide") || entry.target.contains("notesSlides/"))
    else {
        return Ok(String::new());
    };

    let Some(notes_xml) = read_zip_entry_string(
        archive,
        &notes_entry.target,
        total_bytes,
        DocumentParseError::InvalidPptxArchive,
    )?
    else {
        return Ok(String::new());
    };

    parse_drawingml_xml(&notes_xml, true)
}

fn parse_drawingml_xml(xml: &str, skip_notes_metadata_shapes: bool) -> Result<String, DocumentParseError> {
    let mut reader = Reader::from_str(xml);
    let mut builder = StructuredTextBuilder::default();
    let mut sp_depth = 0usize;
    let mut skip_sp_at_depth: Option<usize> = None;
    let mut in_slidenum_fld = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().into_inner();
                match name {
                    "sp" => {
                        sp_depth += 1;
                    }
                    "ph" if skip_notes_metadata_shapes && sp_depth > 0 => {
                        if matches!(attr_value(&e, "type").as_deref(), Some("sldNum" | "sldImg")) {
                            skip_sp_at_depth.get_or_insert(sp_depth);
                        }
                    }
                    "fld" if attr_value(&e, "type").as_deref() == Some("slidenum") => {
                        in_slidenum_fld = true;
                    }
                    _ if skip_sp_at_depth.is_some() || in_slidenum_fld => {}
                    "tbl" => builder.start_table(),
                    "tr" => builder.start_row(),
                    "tc" => builder.start_cell(),
                    "p" => builder.start_paragraph(),
                    "t" => builder.in_text = true,
                    "tab" => builder.push_tab(),
                    "br" => builder.push_break(),
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let name = e.local_name().into_inner();
                match name {
                    "ph" if skip_notes_metadata_shapes && sp_depth > 0 => {
                        if matches!(attr_value(&e, "type").as_deref(), Some("sldNum" | "sldImg")) {
                            skip_sp_at_depth.get_or_insert(sp_depth);
                        }
                    }
                    _ if skip_sp_at_depth.is_some() || in_slidenum_fld => {}
                    "tab" => builder.push_tab(),
                    "br" => builder.push_break(),
                    _ => {}
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().into_inner();
                match name {
                    "sp" => {
                        if skip_sp_at_depth == Some(sp_depth) {
                            skip_sp_at_depth = None;
                        }
                        sp_depth = sp_depth.saturating_sub(1);
                    }
                    "fld" if in_slidenum_fld => {
                        in_slidenum_fld = false;
                    }
                    _ if skip_sp_at_depth.is_some() || in_slidenum_fld => {}
                    "t" => builder.in_text = false,
                    "p" => builder.end_paragraph(),
                    "tc" => builder.end_cell(),
                    "tr" => builder.end_row(),
                    "tbl" => builder.end_table(),
                    _ => {}
                }
            }
            Ok(Event::Text(e)) if skip_sp_at_depth.is_none() && !in_slidenum_fld && builder.in_text => {
                builder.push_str(&e.xml10_content());
            }
            Ok(Event::CData(e)) if skip_sp_at_depth.is_none() && !in_slidenum_fld && builder.in_text => {
                builder.push_str(&e.xml10_content());
            }
            Ok(Event::GeneralRef(e)) if skip_sp_at_depth.is_none() && !in_slidenum_fld && builder.in_text => {
                push_general_ref(&mut builder, &e);
            }
            Ok(Event::Eof) => break,
            Err(err) => {
                return Err(DocumentParseError::InvalidPptxArchive(err.to_string()));
            }
            _ => {}
        }
    }

    Ok(builder.out)
}

fn extract_ppt_text(bytes: &[u8]) -> Result<String, DocumentParseError> {
    if bytes.starts_with(b"PK\x03\x04") {
        return extract_pptx_text(bytes);
    }

    if !bytes.starts_with(&OLE2_MAGIC) {
        return Err(DocumentParseError::InvalidPptSignature);
    }

    let mut comp = cfb::CompoundFile::open(Cursor::new(bytes))
        .map_err(|err| DocumentParseError::PptExtraction(err.to_string()))?;

    if comp.exists("/EncryptedSummary") {
        return Err(DocumentParseError::PptExtraction(
            "Password-protected or encrypted PPT files are not supported. Remove the password or save as PPTX."
                .to_owned(),
        ));
    }

    let stream = comp
        .open_stream("/PowerPoint Document")
        .map_err(|_| DocumentParseError::PptExtraction("Missing PowerPoint Document stream".to_owned()))?;

    let mut stream_bytes = Vec::new();
    stream
        .take(MAX_STORED_FILE_BYTES + 1)
        .read_to_end(&mut stream_bytes)
        .map_err(|err| DocumentParseError::PptExtraction(err.to_string()))?;

    if stream_bytes.len() as u64 > MAX_STORED_FILE_BYTES {
        return Err(DocumentParseError::DocumentTooLarge);
    }

    let mut blocks = Vec::new();
    walk_ppt_records(&stream_bytes, 0, &mut blocks);

    Ok(blocks.join("\n\n"))
}

fn walk_ppt_records(data: &[u8], depth: usize, out: &mut Vec<String>) {
    if depth > MAX_PPT_RECORD_DEPTH {
        return;
    }

    let mut offset = 0usize;
    while let Some(header_end) = offset.checked_add(8) {
        if header_end > data.len() {
            break;
        }

        let ver_instance = u16::from_le_bytes([data[offset], data[offset + 1]]);
        let rec_type = u16::from_le_bytes([data[offset + 2], data[offset + 3]]);
        let rec_len = u32::from_le_bytes([data[offset + 4], data[offset + 5], data[offset + 6], data[offset + 7]]);

        let Some(payload_end) = header_end.checked_add(rec_len as usize) else {
            break;
        };
        if payload_end > data.len() {
            break;
        }

        let payload = &data[header_end..payload_end];
        offset = payload_end;

        if rec_type == PPT_RECORD_MAIN_MASTER {
            continue;
        }

        if (ver_instance & 0x000F) == 0x000F {
            walk_ppt_records(payload, depth + 1, out);
            continue;
        }

        let decoded = match rec_type {
            PPT_RECORD_TEXT_CHARS_ATOM => {
                let units: Vec<u16> = payload
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes(*pair))
                    .collect();
                Some(String::from_utf16_lossy(&units))
            }
            PPT_RECORD_TEXT_BYTES_ATOM => Some(decode_cp1252(payload)),
            _ => None,
        };

        if let Some(raw) = decoded {
            let cleaned = raw.replace(['\r', '\u{000B}'], "\n");
            let trimmed = cleaned.trim();
            if !trimmed.is_empty() && out.last().map(String::as_str) != Some(trimmed) {
                out.push(trimmed.to_owned());
            }
        }
    }
}

fn decode_cp1252(bytes: &[u8]) -> String {
    const WIN1252_EXTRA: [char; 32] = [
        '€', '\u{FFFD}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{FFFD}', 'Ž', '\u{FFFD}',
        '\u{FFFD}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{FFFD}', 'ž', 'Ÿ',
    ];

    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            0x80..=0x9F => out.push(WIN1252_EXTRA[usize::from(b - 0x80)]),
            _ => out.push(char::from(b)),
        }
    }
    out
}

fn normalize_text(input: &str) -> String {
    let unified = input.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    let mut blank_run = 0usize;

    for raw_line in unified.split('\n') {
        let collapsed = collapse_horizontal_whitespace(raw_line);
        let cleaned = collapse_toc_leaders(&collapsed);
        let trimmed = cleaned.trim();

        if trimmed.is_empty() {
            if !lines.is_empty() && blank_run == 0 {
                lines.push(String::new());
            }
            blank_run += 1;
            continue;
        }

        if is_decorative_divider(trimmed) || is_page_number_boilerplate(trimmed) {
            continue;
        }

        blank_run = 0;
        lines.push(trimmed.to_owned());
    }

    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }

    lines.join("\n")
}

fn collapse_horizontal_whitespace(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut prev_space = false;

    for ch in line.chars() {
        if ch == '\0' {
            continue;
        }
        if matches!(ch, ' ' | '\t' | '\u{00A0}') {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            prev_space = false;
            out.push(ch);
        }
    }

    out.trim().to_owned()
}

fn collapse_toc_leaders(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '.' {
            let mut count = 1usize;
            while chars.peek() == Some(&'.') {
                chars.next();
                count += 1;
            }
            if count >= 4 {
                if !out.ends_with(' ') && !out.is_empty() {
                    out.push(' ');
                }
                while chars.peek() == Some(&' ') {
                    chars.next();
                }
            } else {
                for _ in 0..count {
                    out.push('.');
                }
            }
        } else if ch == '_' {
            let mut count = 1usize;
            while chars.peek() == Some(&'_') {
                chars.next();
                count += 1;
            }
            let keep = count.min(8);
            for _ in 0..keep {
                out.push('_');
            }
        } else {
            out.push(ch);
        }
    }

    out.trim().to_owned()
}

fn is_decorative_divider(line: &str) -> bool {
    let mut non_space_count = 0usize;
    for ch in line.chars() {
        if ch == ' ' {
            continue;
        }
        if !matches!(ch, '-' | '_' | '=' | '*' | '.' | '~' | '─' | '═') {
            return false;
        }
        non_space_count += 1;
    }
    non_space_count >= 4
}

fn is_page_number_boilerplate(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();

    if let Some(rest) = lower.strip_prefix("page ") {
        let rest = rest.trim();
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
        if let Some((left, right)) = rest.split_once(" of ") {
            let left = left.trim();
            let right = right.trim();
            return !left.is_empty()
                && !right.is_empty()
                && left.bytes().all(|b| b.is_ascii_digit())
                && right.bytes().all(|b| b.is_ascii_digit());
        }
        if let Some((left, right)) = rest.split_once('/') {
            let left = left.trim();
            let right = right.trim();
            return !left.is_empty()
                && !right.is_empty()
                && left.bytes().all(|b| b.is_ascii_digit())
                && right.bytes().all(|b| b.is_ascii_digit());
        }
        return false;
    }

    for delim in ['-', '—', '–'] {
        if let Some(inner) = lower.strip_prefix(delim).and_then(|s| s.strip_suffix(delim)) {
            let inner = inner.trim();
            if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }

    false
}

fn find_preferred_split(window: &str) -> Option<usize> {
    let min_offset = window.len() / 2;

    if let Some(pos) = find_section_split(window, min_offset) {
        return Some(pos);
    }

    if let Some(pos) = window.rfind("\n\n")
        && pos >= min_offset
    {
        return Some(pos + 2);
    }

    for marker in [". ", "? ", "! ", "\n"] {
        if let Some(pos) = window.rfind(marker)
            && pos >= min_offset
        {
            return Some(pos + marker.len());
        }
    }

    window.rfind(' ').filter(|&pos| pos >= min_offset).map(|pos| pos + 1)
}

fn find_section_split(window: &str, min_offset: usize) -> Option<usize> {
    const HEADING_PREFIXES: [&str; 9] = [
        "slide ", "page ", "#", "chapter ", "module ", "unit ", "section ", "lesson ", "part ",
    ];

    let mut search_end = window.len();
    while let Some(pos) = window[..search_end].rfind("\n\n") {
        if pos < min_offset {
            break;
        }
        let after = window[pos + 2..].trim_start_matches([' ', '\t']);
        let lower_prefix: String = after.chars().take(12).collect::<String>().to_ascii_lowercase();
        if HEADING_PREFIXES.iter().any(|prefix| lower_prefix.starts_with(prefix)) {
            return Some(pos + 2);
        }
        search_end = pos;
    }

    None
}
