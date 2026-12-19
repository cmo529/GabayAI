use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::models::{GenerationDensity, GenerationMode};
use crate::services::document_parser::TextChunk;

const MAX_OUTLINE_HEADINGS: usize = 20;
const MAX_HEADING_CHARS: usize = 70;
const MAX_PRIORITY_KEYWORDS: usize = 24;
const MAX_KEY_RELATIONSHIPS: usize = 12;
const MAX_RELATIONSHIP_CHARS: usize = 110;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceProfile {
    #[default]
    LectureDocument,
    QuizBank,
    Mixed,
}

impl SourceProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::LectureDocument => "lecture_document",
            Self::QuizBank => "quiz_bank",
            Self::Mixed => "mixed",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::LectureDocument => "Lecture / Prose Notes",
            Self::QuizBank => "Explicit Quiz / Exam Bank",
            Self::Mixed => "Mixed Lecture & Practice Questions",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalyticalFocus {
    ComparisonsAndTradeoffs,
    CauseEffectAndFailures,
    ProcessesAndDecisions,
    ClassificationsAndRoles,
    DefinitionsAndDistinctions,
}

impl AnalyticalFocus {
    pub fn prompt_cue(self) -> &'static str {
        match self {
            Self::ComparisonsAndTradeoffs => {
                "Comparisons & trade-offs (contrast mechanisms, pros/cons, and when one option beats another)"
            }
            Self::CauseEffectAndFailures => {
                "Cause-effect & failure modes (diagnose symptoms, predict outcomes, and spot root causes)"
            }
            Self::ProcessesAndDecisions => {
                "Processes & decision rules (sequence steps, apply thresholds, and choose the right action in a scenario)"
            }
            Self::ClassificationsAndRoles => {
                "Classifications & component roles (assign responsibilities and distinguish multi-factor traits)"
            }
            Self::DefinitionsAndDistinctions => {
                "Precise distinctions & misconceptions (test subtle conceptual boundaries rather than surface wording)"
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkAnalysisContext {
    #[serde(default)]
    pub deck_title: Option<String>,
    #[serde(default)]
    pub document_profile: SourceProfile,
    #[serde(default)]
    pub chunk_profile: SourceProfile,
    #[serde(default)]
    pub document_outline: Vec<String>,
    #[serde(default)]
    pub active_section: Option<String>,
    #[serde(default)]
    pub priority_keywords: Vec<String>,
    #[serde(default)]
    pub key_relationships: Vec<String>,
    #[serde(default)]
    pub analytical_focuses: Vec<AnalyticalFocus>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageTargets {
    pub min_quiz: usize,
    pub max_quiz: usize,
    pub min_flashcards: usize,
    pub max_flashcards: usize,
    pub quiz_floor: usize,
    pub flashcard_floor: usize,
}

impl ChunkAnalysisContext {
    pub fn effective_profile(&self) -> SourceProfile {
        self.chunk_profile
    }

    pub fn coverage_targets(
        &self,
        chunk_text: &str,
        mode: GenerationMode,
        visual_page_count: Option<usize>,
    ) -> CoverageTargets {
        self.coverage_targets_with_density(chunk_text, mode, visual_page_count, GenerationDensity::Normal)
    }

    pub fn coverage_targets_with_density(
        &self,
        chunk_text: &str,
        mode: GenerationMode,
        visual_page_count: Option<usize>,
        density: GenerationDensity,
    ) -> CoverageTargets {
        if self.effective_profile() == SourceProfile::QuizBank {
            return CoverageTargets::default();
        }

        let visual_pages = visual_page_count.unwrap_or(0);
        let keyword_units = self.priority_keywords.len().min(20);
        if keyword_units < 4 && visual_pages < 2 {
            return CoverageTargets::default();
        }

        let section_count = count_chunk_sections(chunk_text);
        let (unique_fact_lines, distinct_chars) = count_distinct_content_signals(chunk_text);

        let text_units = (distinct_chars / 200).min(14);
        let structural_units = section_count.saturating_mul(2).min(16);
        let fact_units = (unique_fact_lines / 2).min(14);
        let rel_units = self.key_relationships.len().min(12);
        let visual_units = (visual_pages.saturating_mul(3) / 2).min(14);

        let lexical_signal = keyword_units.max(rel_units.saturating_mul(2));
        let content_signal = text_units.max(fact_units).max(structural_units).max(visual_units);
        let concept_score = ((lexical_signal + content_signal) / 2).max(visual_units).clamp(4, 16);

        let (mut min_quiz, mut max_quiz, mut min_flashcards, mut max_flashcards) = match mode {
            GenerationMode::QuizOnly => {
                let min_q = ((concept_score * 3) / 4).clamp(4, 12);
                let max_q = (min_q + 4).min(16);
                (min_q, max_q, 0, 0)
            }
            GenerationMode::FlashcardsOnly => {
                let min_f = ((concept_score * 4) / 5).clamp(4, 14);
                let max_f = (min_f + 4).min(18);
                (0, 0, min_f, max_f)
            }
            GenerationMode::Both => {
                let min_q = ((concept_score * 2) / 3).clamp(4, 11);
                let max_q = (min_q + 4).min(15);
                let min_f = ((concept_score * 3) / 4).clamp(4, 12);
                let max_f = (min_f + 4).min(16);
                (min_q, max_q, min_f, max_f)
            }
        };

        match density {
            GenerationDensity::Light => {
                if min_quiz > 0 {
                    min_quiz = ((min_quiz as f64) * 0.55).round().max(2.0) as usize;
                    max_quiz = (min_quiz + 2).max(min_quiz);
                }
                if min_flashcards > 0 {
                    min_flashcards = ((min_flashcards as f64) * 0.55).round().max(2.0) as usize;
                    max_flashcards = (min_flashcards + 2).max(min_flashcards);
                }
            }
            GenerationDensity::Normal => {}
            GenerationDensity::Thorough => {
                if min_quiz > 0 {
                    min_quiz = (((min_quiz as f64) * 1.35).round() as usize).clamp(4, 16);
                    max_quiz = (min_quiz + 4).min(20);
                }
                if min_flashcards > 0 {
                    min_flashcards = (((min_flashcards as f64) * 1.35).round() as usize).clamp(4, 16);
                    max_flashcards = (min_flashcards + 4).min(20);
                }
            }
        }

        let substantive = section_count >= 3
            || visual_pages >= 3
            || (distinct_chars >= 1_400 && (unique_fact_lines >= 4 || self.key_relationships.len() >= 2))
            || distinct_chars >= 2_200;
        let quiz_floor = if density == GenerationDensity::Light {
            0
        } else if substantive && mode.includes_quiz() {
            ((min_quiz * 2) / 3).max(5).min(min_quiz)
        } else {
            0
        };
        let flashcard_floor = if density == GenerationDensity::Light {
            0
        } else if substantive && mode.includes_flashcards() {
            ((min_flashcards * 2) / 3).max(5).min(min_flashcards)
        } else {
            0
        };

        CoverageTargets {
            min_quiz,
            max_quiz,
            min_flashcards,
            max_flashcards,
            quiz_floor,
            flashcard_floor,
        }
    }

    pub fn prompt_brief(&self) -> String {
        self.build_prompt_brief(None, None)
    }

    pub fn prompt_brief_for_mode(
        &self,
        chunk_text: &str,
        mode: GenerationMode,
        visual_page_count: Option<usize>,
    ) -> String {
        self.prompt_brief_for_mode_with_density(chunk_text, mode, visual_page_count, GenerationDensity::Normal)
    }

    pub fn prompt_brief_for_mode_with_density(
        &self,
        chunk_text: &str,
        mode: GenerationMode,
        visual_page_count: Option<usize>,
        density: GenerationDensity,
    ) -> String {
        let targets = self.coverage_targets_with_density(chunk_text, mode, visual_page_count, density);
        let coverage_line = match mode {
            GenerationMode::QuizOnly if targets.min_quiz > 0 => Some(format!(
                "{}-{} thorough, non-overlapping quiz questions covering every distinct concept, comparison, list, and workflow step",
                targets.min_quiz, targets.max_quiz
            )),
            GenerationMode::FlashcardsOnly if targets.min_flashcards > 0 => Some(format!(
                "{}-{} atomic active-recall flashcards covering every Priority Keyword, contrast, and rule",
                targets.min_flashcards, targets.max_flashcards
            )),
            GenerationMode::Both if targets.min_quiz > 0 && targets.min_flashcards > 0 => Some(format!(
                "{}-{} active-recall flashcards AND {}-{} diverse, applied quiz questions covering all distinct concepts",
                targets.min_flashcards, targets.max_flashcards, targets.min_quiz, targets.max_quiz
            )),
            _ => None,
        };
        self.build_prompt_brief(coverage_line.as_deref(), Some(mode))
    }

    fn build_prompt_brief(&self, coverage_line: Option<&str>, mode: Option<GenerationMode>) -> String {
        let mut out = String::from("Document Analysis:\n");
        let _ = writeln!(out, "- Source Type: {}", self.effective_profile().label());

        if let Some(section) = self.active_section.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let _ = writeln!(out, "- Active Section: {section}");
        }

        if self.document_outline.len() > 1 {
            let _ = writeln!(out, "- Document Outline: {}", self.document_outline.join(" | "));
        }

        let strict_quiz_bank_only =
            self.effective_profile() == SourceProfile::QuizBank && mode == Some(GenerationMode::QuizOnly);

        if !strict_quiz_bank_only {
            if !self.priority_keywords.is_empty() {
                let _ = writeln!(out, "- Priority Keywords: {}", self.priority_keywords.join(", "));
            }

            if !self.key_relationships.is_empty() {
                out.push_str("- Key Concepts & Definitions:\n");
                for rel in &self.key_relationships {
                    let _ = writeln!(out, "  * {rel}");
                }
            }

            if !self.analytical_focuses.is_empty() {
                let cues: Vec<&str> = self.analytical_focuses.iter().map(|focus| focus.prompt_cue()).collect();
                let _ = writeln!(out, "- Analytical Angles to Test: {}", cues.join("; "));
            }
        }

        if let Some(target) = coverage_line {
            let _ = writeln!(out, "- Coverage Target: Generate {target}.");
        }

        out
    }
}

pub fn classify_text_profile(text: &str) -> SourceProfile {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    if lines.iter().all(|line| line.is_empty()) {
        return SourceProfile::LectureDocument;
    }

    let mut option_letters: Vec<Option<char>> = vec![None; lines.len()];
    let mut is_answer_line = vec![false; lines.len()];
    let mut is_question_stem_line = vec![false; lines.len()];

    for (idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        option_letters[idx] = parse_option_letter(line);
        is_answer_line[idx] = is_explicit_answer_line(line);
        is_question_stem_line[idx] = is_explicit_question_stem(line);
    }

    // Confirm option lines only when at least 2 distinct option letters appear within an 8-line window.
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

    // Count contiguous option groups, mark their preceding stems and trailing explanations, and count standalone question+answer blocks.
    let mut is_option_block_stem = vec![false; lines.len()];
    let mut is_explanation_line = vec![false; lines.len()];
    let mut explicit_question_blocks = 0usize;
    let mut idx = 0usize;
    let mut floor_line = 0usize;
    while idx < lines.len() {
        if is_confirmed_option[idx] {
            explicit_question_blocks += 1;

            // Mark the immediately preceding stem lines (handles unnumbered stems from Word lists).
            let mut back = idx;
            let mut stem_lines_seen = 0usize;
            while back > floor_line {
                let prev = back - 1;
                let prev_trimmed = lines[prev];
                if prev_trimmed.is_empty() {
                    if stem_lines_seen > 0 {
                        if prev > floor_line && !lines[prev - 1].is_empty() {
                            back = prev;
                            continue;
                        }
                        break;
                    }
                    back = prev;
                    continue;
                }
                if is_confirmed_option[prev]
                    || is_answer_line[prev]
                    || is_explanation_line[prev]
                    || is_bare_container_heading(prev_trimmed)
                    || is_quiz_section_heading(prev_trimmed)
                {
                    break;
                }
                is_option_block_stem[prev] = true;
                stem_lines_seen += 1;
                back = prev;
                if stem_lines_seen >= 4 {
                    break;
                }
            }

            while idx < lines.len() && (is_confirmed_option[idx] || lines[idx].is_empty() || is_answer_line[idx]) {
                idx += 1;
            }
            if idx < lines.len() && is_explicit_explanation_line(lines[idx]) {
                let mut exp_lines = 0usize;
                while idx < lines.len()
                    && !lines[idx].is_empty()
                    && !is_confirmed_option[idx]
                    && !is_question_stem_line[idx]
                    && !is_quiz_section_heading(lines[idx])
                    && exp_lines < 4
                {
                    is_explanation_line[idx] = true;
                    exp_lines += 1;
                    idx += 1;
                }
            }
            floor_line = idx;
            continue;
        }
        if is_question_stem_line[idx] {
            let lookahead_end = (idx + 5).min(lines.len());
            let has_nearby_answer_or_opts =
                (idx + 1..lookahead_end).any(|j| is_confirmed_option[j] || is_answer_line[j]);
            if has_nearby_answer_or_opts {
                explicit_question_blocks += 1;
                idx = lookahead_end;
                floor_line = idx;
                continue;
            }
        }
        idx += 1;
    }

    let mut total_non_empty_lines = 0usize;
    let mut total_non_empty_chars = 0usize;
    let mut quiz_lines = 0usize;
    let mut prose_chars = 0usize;

    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        total_non_empty_lines += 1;
        let line_chars = line.chars().count();
        total_non_empty_chars += line_chars;

        let next_has_quiz = (i + 1..(i + 4).min(lines.len())).any(|j| is_confirmed_option[j] || is_answer_line[j]);
        let line_is_quiz = is_confirmed_option[i]
            || is_answer_line[i]
            || is_option_block_stem[i]
            || is_explanation_line[i]
            || (is_question_stem_line[i] && (next_has_quiz || line.ends_with('?')));

        if line_is_quiz {
            quiz_lines += 1;
        } else if !is_bare_container_heading(line) && !is_quiz_section_heading(line) {
            prose_chars += line_chars;
        }
    }

    if (explicit_question_blocks >= 2
        && (prose_chars < 350
            || (quiz_lines * 100 >= total_non_empty_lines.max(1) * 70
                && prose_chars * 100 <= total_non_empty_chars.max(1) * 20)))
        || (explicit_question_blocks == 1 && prose_chars < 250 && quiz_lines * 100 >= total_non_empty_lines.max(1) * 50)
    {
        SourceProfile::QuizBank
    } else if explicit_question_blocks >= 1 && prose_chars >= 250 {
        SourceProfile::Mixed
    } else {
        SourceProfile::LectureDocument
    }
}

fn is_explicit_explanation_line(line: &str) -> bool {
    let lower = line.trim_start().to_ascii_lowercase();
    ["explanation:", "rationale:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_quiz_section_heading(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.chars().count() > 80 {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "quiz"
        || lower.starts_with("multiple choice")
        || lower.starts_with("part ")
        || lower.starts_with("section ")
    {
        return true;
    }
    if let Some((prefix, rest)) = trimmed.split_once(". ") {
        let is_roman =
            !prefix.is_empty() && prefix.len() <= 5 && prefix.chars().all(|c| matches!(c, 'I' | 'V' | 'X' | 'L'));
        if is_roman && !rest.trim().is_empty() {
            return true;
        }
    }
    false
}

pub fn analyze_document_chunks(
    deck_title: Option<&str>,
    full_text: &str,
    chunks: &[TextChunk],
) -> Vec<ChunkAnalysisContext> {
    let normalized_title = deck_title.map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let document_profile = classify_text_profile(full_text);
    let headings = extract_headings_with_offsets(full_text);
    let document_outline = build_document_outline(&headings);

    let mut contexts = Vec::with_capacity(chunks.len());
    let mut search_cursor = 0usize;

    for chunk in chunks {
        let chunk_start = locate_chunk_offset(full_text, &chunk.content, search_cursor);
        search_cursor = advance_char_boundary(full_text, chunk_start);

        let active_section = resolve_active_section(&headings, chunk_start, &chunk.content);
        let raw_chunk_profile = classify_text_profile(&chunk.content);
        let chunk_profile = if chunk.char_count < 180 && raw_chunk_profile == SourceProfile::LectureDocument {
            document_profile
        } else {
            raw_chunk_profile
        };

        let (priority_keywords, key_relationships) = extract_keywords_and_relationships(&chunk.content);
        let analytical_focuses = detect_analytical_focuses(&chunk.content);

        contexts.push(ChunkAnalysisContext {
            deck_title: normalized_title.clone(),
            document_profile,
            chunk_profile,
            document_outline: document_outline.clone(),
            active_section,
            priority_keywords,
            key_relationships,
            analytical_focuses,
        });
    }

    contexts
}

pub fn analyze_chunk_standalone(chunk_text: &str) -> ChunkAnalysisContext {
    let profile = classify_text_profile(chunk_text);
    let headings = extract_headings_with_offsets(chunk_text);
    let document_outline = build_document_outline(&headings);
    let active_section = headings.first().map(|entry| entry.title.clone());
    let (priority_keywords, key_relationships) = extract_keywords_and_relationships(chunk_text);
    let analytical_focuses = detect_analytical_focuses(chunk_text);

    ChunkAnalysisContext {
        deck_title: None,
        document_profile: profile,
        chunk_profile: profile,
        document_outline,
        active_section,
        priority_keywords,
        key_relationships,
        analytical_focuses,
    }
}

fn parse_option_letter(line: &str) -> Option<char> {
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

fn is_explicit_answer_line(line: &str) -> bool {
    let lower = line.trim_start().to_ascii_lowercase();
    ["answer:", "ans:", "correct answer:", "correct option:", "key:"]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn is_explicit_question_stem(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return false;
    }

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
    let had_q_prefix = after_q.len() < trimmed.len();
    let digit_len = after_q.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 {
        return false;
    }

    let rest = &after_q[digit_len..];
    let Some(delim) = rest.chars().next() else {
        return false;
    };
    if !matches!(delim, '.' | ')' | ':') {
        return false;
    }
    let body = rest[delim.len_utf8()..].trim_start();
    if body.is_empty() {
        return false;
    }

    had_q_prefix || body.ends_with('?') || body.contains("____") || body.contains("___")
}

fn is_bare_container_heading(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    lower.starts_with('#')
        || parse_slide_or_page_prefix(&lower).is_some()
        || lower == "speaker notes:"
        || lower == "notes:"
}

fn parse_slide_or_page_prefix(lower: &str) -> Option<usize> {
    let prefix_len = if lower.starts_with("slide ") {
        "slide ".len()
    } else if lower.starts_with("page ") {
        "page ".len()
    } else {
        return None;
    };
    let rest = &lower[prefix_len..];
    let digits_len = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len == 0 {
        return None;
    }
    let after_digits = rest[digits_len..].trim_start();
    if after_digits.starts_with(':') {
        Some(prefix_len + digits_len)
    } else {
        None
    }
}

#[derive(Clone, Debug)]
struct HeadingEntry {
    offset: usize,
    title: String,
}

fn extract_headings_with_offsets(text: &str) -> Vec<HeadingEntry> {
    let mut entries = Vec::new();
    let lines = collect_line_spans(text);

    let mut i = 0usize;
    while i < lines.len() {
        let span = &lines[i];
        let trimmed = span.text.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if trimmed.starts_with('#') {
            let cleaned = trimmed.trim_start_matches('#').trim();
            if !cleaned.is_empty() && cleaned.chars().count() <= 100 {
                entries.push(HeadingEntry {
                    offset: span.start_byte,
                    title: truncate_heading(cleaned),
                });
            }
            i += 1;
            continue;
        }

        if let Some(slide_heading) = parse_slide_heading(trimmed, lines.get(i + 1).map(|s| s.text.trim())) {
            entries.push(HeadingEntry {
                offset: span.start_byte,
                title: truncate_heading(&slide_heading),
            });
            i += 1;
            continue;
        }

        if is_academic_section_heading(trimmed) {
            entries.push(HeadingEntry {
                offset: span.start_byte,
                title: truncate_heading(trimmed.trim_end_matches(':').trim()),
            });
            i += 1;
            continue;
        }

        if is_standalone_title_line(&lines, i) {
            entries.push(HeadingEntry {
                offset: span.start_byte,
                title: truncate_heading(trimmed.trim_end_matches(':').trim()),
            });
        }

        i += 1;
    }

    entries
}

struct LineSpan<'a> {
    start_byte: usize,
    text: &'a str,
}

fn collect_line_spans(text: &str) -> Vec<LineSpan<'_>> {
    let mut spans = Vec::new();
    let mut offset = 0usize;
    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        spans.push(LineSpan {
            start_byte: offset,
            text: line,
        });
        offset += raw_line.len() + 1;
    }
    spans
}

fn parse_slide_heading(line: &str, next_line: Option<&str>) -> Option<String> {
    let lower = line.to_ascii_lowercase();
    let label_end = parse_slide_or_page_prefix(&lower)?;
    let after_colon = line[label_end..].trim_start();

    let label = line[..label_end].trim();
    let inline_title = after_colon[1..].trim();
    if !inline_title.is_empty() {
        return Some(format!("{label}: {inline_title}"));
    }

    if let Some(next) = next_line
        && !next.is_empty()
        && next.chars().count() <= 80
        && !next.contains(" | ")
        && !starts_with_bullet_or_option(next)
        && !is_bare_container_heading(next)
        && !next.ends_with('.')
    {
        return Some(format!("{label}: {next}"));
    }

    Some(label.to_owned())
}

fn is_academic_section_heading(line: &str) -> bool {
    if line.chars().count() > 90 || line.contains(" | ") {
        return false;
    }
    let lower = line.to_ascii_lowercase();
    const PREFIXES: [&str; 6] = ["chapter ", "module ", "unit ", "section ", "lesson ", "part "];
    let Some(prefix) = PREFIXES.iter().find(|&&p| lower.starts_with(p)) else {
        return false;
    };
    let after = &lower[prefix.len()..];
    after.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
}

fn is_standalone_title_line(lines: &[LineSpan<'_>], idx: usize) -> bool {
    let line = lines[idx].text.trim();
    let char_len = line.chars().count();
    if !(4..=75).contains(&char_len) {
        return false;
    }
    if line.contains(" | ")
        || line.ends_with('.')
        || line.ends_with(',')
        || line.ends_with(';')
        || line.ends_with('?')
        || starts_with_bullet_or_option(line)
        || is_explicit_answer_line(line)
        || is_explicit_question_stem(line)
        || is_bare_container_heading(line)
    {
        return false;
    }

    // Ignore `Term: explanation...` lines; only allow short trailing-colon headings like `Key Takeaways:`.
    if let Some((before_colon, after_colon)) = line.split_once(':')
        && (!after_colon.trim().is_empty() || before_colon.split_whitespace().count() > 6)
    {
        return false;
    }

    let prev_blank = idx == 0 || lines[idx - 1].text.trim().is_empty();
    if !prev_blank {
        return false;
    }

    let mut lookahead = idx + 1;
    while lookahead < lines.len() && lines[lookahead].text.trim().is_empty() {
        lookahead += 1;
    }
    let Some(next) = lines.get(lookahead).map(|s| s.text.trim()) else {
        return false;
    };
    !next.is_empty() && next.chars().count() > char_len.min(20)
}

fn strip_leading_bullet(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if matches!(
        first,
        '-' | '*' | '•' | '●' | '○' | '▪' | '▫' | '◦' | '‣' | '➢' | '➤' | '→'
    ) {
        let rest = chars.as_str();
        if rest.chars().next().is_some_and(char::is_whitespace) || first != '-' && first != '*' {
            return Some(rest.trim_start());
        }
    }
    None
}

fn starts_with_bullet_or_option(line: &str) -> bool {
    let trimmed = line.trim_start();
    strip_leading_bullet(trimmed).is_some() || parse_option_letter(trimmed).is_some() || {
        let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
        digits > 0 && trimmed[digits..].chars().next().is_some_and(|c| matches!(c, '.' | ')'))
    }
}

fn truncate_heading(title: &str) -> String {
    let collapsed: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let prefix: String = chars.by_ref().take(MAX_HEADING_CHARS).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

fn build_document_outline(headings: &[HeadingEntry]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut outline = Vec::new();
    for entry in headings {
        let key = entry.title.to_ascii_lowercase();
        if seen.insert(key) {
            outline.push(entry.title.clone());
            if outline.len() >= MAX_OUTLINE_HEADINGS {
                break;
            }
        }
    }
    outline
}

fn locate_chunk_offset(full_text: &str, chunk_content: &str, search_cursor: usize) -> usize {
    let trimmed = chunk_content.trim();
    if trimmed.is_empty() || full_text.is_empty() {
        return 0;
    }

    let probe_len = trimmed
        .char_indices()
        .nth(80)
        .map(|(idx, _)| idx)
        .unwrap_or(trimmed.len());
    let probe = &trimmed[..probe_len];

    if search_cursor < full_text.len()
        && let Some(rel) = full_text[search_cursor..].find(probe)
    {
        return search_cursor + rel;
    }

    full_text.find(probe).unwrap_or(search_cursor.min(full_text.len()))
}

fn advance_char_boundary(text: &str, offset: usize) -> usize {
    if offset >= text.len() {
        return text.len();
    }
    let ch_len = text[offset..].chars().next().map_or(1, char::len_utf8);
    (offset + ch_len).min(text.len())
}

fn resolve_active_section(headings: &[HeadingEntry], chunk_start: usize, chunk_content: &str) -> Option<String> {
    if chunk_start > 0 {
        let half_chunk_end = chunk_start.saturating_add((chunk_content.len() * 55) / 100);
        if let Some(primary_in_chunk) = headings
            .iter()
            .find(|entry| entry.offset > chunk_start && entry.offset <= half_chunk_end)
        {
            return Some(primary_in_chunk.title.clone());
        }
    }

    if let Some(found) = headings
        .iter()
        .rfind(|entry| entry.offset <= chunk_start)
        .map(|entry| entry.title.clone())
    {
        return Some(found);
    }

    extract_headings_with_offsets(chunk_content)
        .into_iter()
        .next()
        .map(|entry| entry.title)
}

#[derive(Clone, Debug)]
struct KeywordCandidate {
    display: String,
    score: i32,
    first_pos: usize,
    is_multi_word: bool,
}

fn extract_keywords_and_relationships(text: &str) -> (Vec<String>, Vec<String>) {
    let mut candidates: HashMap<String, KeywordCandidate> = HashMap::new();
    let mut covered_acronyms: HashSet<String> = HashSet::new();
    let mut relationships: Vec<String> = Vec::new();
    let mut seen_rel_keys: HashSet<String> = HashSet::new();

    // 1. Parenthetical acronym expansions: `Translation Lookaside Buffer (TLB)`
    extract_acronym_expansions(text, &mut candidates, &mut covered_acronyms);

    // 2. Explicit definitions (`Term: ...`, `<Subject> is defined as ...`), table rows, and heading concepts.
    let mut in_table = false;
    let mut prev_was_bare_page_or_slide = false;
    let mut line_offset = 0usize;
    for raw_line in text.split('\n') {
        let line = raw_line.trim();
        let current_offset = line_offset;
        line_offset += raw_line.len() + 1;

        if line.is_empty() {
            in_table = false;
            prev_was_bare_page_or_slide = false;
            continue;
        }

        if prev_was_bare_page_or_slide {
            prev_was_bare_page_or_slide = false;
            if !starts_with_bullet_or_option(line)
                && !is_bare_container_heading(line)
                && !line.contains(" | ")
                && !line.ends_with('.')
            {
                let cleaned = clean_candidate_phrase(line);
                if is_valid_phrase_candidate(&cleaned, 1..=6) && !is_generic_label(&cleaned) {
                    add_candidate(&mut candidates, &cleaned, 6, current_offset);
                }
            }
        }

        if line.contains(" | ") {
            if !in_table {
                // Skip header row of table block
                in_table = true;
            } else if let Some((col0, rest)) = line.split_once(" | ") {
                let term = clean_candidate_phrase(col0);
                if is_valid_phrase_candidate(&term, 1..=5) && !term.chars().all(|c| c.is_ascii_digit()) {
                    add_candidate(&mut candidates, &term, 6, current_offset);
                    let rest_clean = rest.split(" | ").next().unwrap_or(rest).trim();
                    if !rest_clean.is_empty() {
                        push_relationship(&mut relationships, &mut seen_rel_keys, &term, rest_clean);
                    }
                }
            }
            continue;
        }
        in_table = false;

        let lower_line = line.to_ascii_lowercase();
        if let Some(label_end) = parse_slide_or_page_prefix(&lower_line) {
            let inline = line[label_end..].trim_start().strip_prefix(':').unwrap_or("").trim();
            if inline.is_empty() {
                prev_was_bare_page_or_slide = true;
            }
        }

        if let Some(heading_concept) = extract_heading_concept(line) {
            add_candidate(&mut candidates, &heading_concept, 6, current_offset);
        }

        if let Some((term, def)) = extract_colon_or_dash_definition(line) {
            add_candidate(&mut candidates, &term, 7, current_offset);
            push_relationship(&mut relationships, &mut seen_rel_keys, &term, def);
        } else if let Some((subject, def)) = extract_clause_definition(line) {
            add_candidate(&mut candidates, &subject, 6, current_offset);
            push_relationship(&mut relationships, &mut seen_rel_keys, &subject, def);
        }
    }

    // 3. Technical acronyms/domain tokens & content n-grams across the chunk.
    extract_lexical_keywords(text, &covered_acronyms, &mut candidates);

    // 4. Subsumption pass: drop single-word candidates already covered by a higher-scored multi-word phrase.
    let multi_word_phrases: Vec<(String, i32)> = candidates
        .iter()
        .filter(|(_, cand)| cand.is_multi_word)
        .map(|(key, cand)| (key.clone(), cand.score))
        .collect();

    let mut ranked: Vec<KeywordCandidate> = candidates
        .into_iter()
        .filter(|(key, cand)| {
            if cand.is_multi_word {
                return true;
            }
            !multi_word_phrases
                .iter()
                .any(|(phrase, phrase_score)| *phrase_score >= cand.score && phrase_contains_word(phrase, key))
        })
        .map(|(_, cand)| cand)
        .collect();

    ranked.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.first_pos.cmp(&b.first_pos)));

    let keywords = ranked
        .into_iter()
        .take(MAX_PRIORITY_KEYWORDS)
        .map(|cand| cand.display)
        .collect();

    (keywords, relationships)
}

fn extract_acronym_expansions(
    text: &str,
    candidates: &mut HashMap<String, KeywordCandidate>,
    covered_acronyms: &mut HashSet<String>,
) {
    let bytes = text.as_bytes();
    let mut idx = 0usize;
    while idx < bytes.len() {
        if bytes[idx] == b'('
            && let Some(close_rel) = text[idx + 1..].find(')')
        {
            let inner = text[idx + 1..idx + 1 + close_rel].trim();
            if is_technical_acronym_token(inner) {
                let prefix_start = text[..idx]
                    .char_indices()
                    .rev()
                    .nth(90)
                    .map(|(pos, _)| pos)
                    .unwrap_or(0);
                let before = text[prefix_start..idx].trim_end();
                if let Some(expansion) = extract_expansion_before_paren(before, inner) {
                    let combined = format!("{expansion} ({inner})");
                    add_candidate(candidates, &combined, 10, idx);
                    covered_acronyms.insert(inner.to_ascii_lowercase());
                }
            }
            idx += close_rel + 2;
            continue;
        }
        idx += advance_one_char_len(&text[idx..]);
    }
}

fn advance_one_char_len(slice: &str) -> usize {
    slice.chars().next().map_or(1, char::len_utf8)
}

fn extract_expansion_before_paren(before: &str, acronym: &str) -> Option<String> {
    let raw_tokens: Vec<&str> = before.split_whitespace().collect();
    if raw_tokens.is_empty() {
        return None;
    }

    let max_words = acronym.chars().filter(|c| c.is_ascii_alphabetic()).count().clamp(2, 6);
    let take_count = raw_tokens.len().min(max_words);
    let slice = &raw_tokens[raw_tokens.len() - take_count..];

    let mut words = Vec::new();
    for token in slice.iter().rev() {
        let cleaned = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '+');
        if cleaned.is_empty()
            || matches!(
                cleaned.to_ascii_lowercase().as_str(),
                "the" | "a" | "an" | "is" | "are" | "of"
            ) && words.is_empty()
        {
            break;
        }
        if token.ends_with(['.', ',', ';', ':', '?', '!']) {
            break;
        }
        words.push(cleaned);
        if words.len() >= max_words {
            break;
        }
    }

    if words.len() < 2 {
        return None;
    }
    words.reverse();
    while words.first().is_some_and(|w| is_stopword(&w.to_ascii_lowercase())) {
        words.remove(0);
    }
    if words.len() < 2 {
        return None;
    }

    let joined = words.join(" ");
    if joined.chars().count() > 60 {
        return None;
    }
    Some(joined)
}

fn extract_heading_concept(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('#') {
        let cleaned = clean_candidate_phrase(rest.trim_start_matches('#'));
        if is_valid_phrase_candidate(&cleaned, 1..=6) {
            return Some(cleaned);
        }
    }

    let lower = trimmed.to_ascii_lowercase();
    if let Some(label_end) = parse_slide_or_page_prefix(&lower)
        && let Some(after) = trimmed[label_end..].trim_start().strip_prefix(':')
    {
        let cleaned = clean_candidate_phrase(after);
        if is_valid_phrase_candidate(&cleaned, 1..=6) {
            return Some(cleaned);
        }
    }

    None
}

fn extract_colon_or_dash_definition(line: &str) -> Option<(String, &str)> {
    let stripped = strip_leading_bullet(line).unwrap_or_else(|| line.trim_start());

    for sep in [": ", " — ", " – ", " - ", " = "] {
        if let Some((left, right)) = stripped.split_once(sep) {
            let term = clean_candidate_phrase(left);
            let def = right.trim();
            if !def.is_empty()
                && !is_generic_label(&term)
                && is_valid_phrase_candidate(&term, 1..=5)
                && !is_explicit_question_stem(line)
            {
                return Some((term, def));
            }
        }
    }
    None
}

fn extract_clause_definition(line: &str) -> Option<(String, &str)> {
    let lower = line.to_ascii_lowercase();
    const PATTERNS: [&str; 6] = [
        " is defined as ",
        " refers to ",
        " means ",
        " consists of ",
        " is a ",
        " is an ",
    ];

    for pat in PATTERNS {
        if let Some(pos) = lower.find(pat) {
            let subject_raw = line[..pos].trim();
            let def = line[pos + pat.len()..].trim();
            let subject = trim_leading_article(subject_raw);
            let cleaned = clean_candidate_phrase(subject);
            if !def.is_empty()
                && !is_generic_label(&cleaned)
                && is_valid_phrase_candidate(&cleaned, 1..=5)
                && cleaned.split_whitespace().all(|w| !is_pronoun_or_meta_subject(w))
            {
                return Some((cleaned, def));
            }
        }
    }
    None
}

fn trim_leading_article(text: &str) -> &str {
    let lower = text.to_ascii_lowercase();
    for article in ["the ", "a ", "an "] {
        if lower.starts_with(article) {
            return text[article.len()..].trim_start();
        }
    }
    text
}

fn is_pronoun_or_meta_subject(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "it" | "this" | "that" | "these" | "those" | "there" | "here" | "which" | "what" | "who"
    )
}

fn push_relationship(relationships: &mut Vec<String>, seen_keys: &mut HashSet<String>, term: &str, definition: &str) {
    if relationships.len() >= MAX_KEY_RELATIONSHIPS {
        return;
    }
    let key = term.to_ascii_lowercase();
    if !seen_keys.insert(key) {
        return;
    }
    let clean_def: String = definition.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean_def.is_empty() {
        return;
    }
    let combined = format!("{term} — {clean_def}");
    let mut chars = combined.chars();
    let snippet: String = chars.by_ref().take(MAX_RELATIONSHIP_CHARS).collect();
    let final_rel = if chars.next().is_some() {
        format!("{snippet}…")
    } else {
        snippet
    };
    relationships.push(final_rel);
}

fn extract_lexical_keywords(
    text: &str,
    covered_acronyms: &HashSet<String>,
    candidates: &mut HashMap<String, KeywordCandidate>,
) {
    let mut unigram_counts: HashMap<String, (String, i32, usize)> = HashMap::new();
    let mut bigram_counts: HashMap<String, (String, i32, usize, bool)> = HashMap::new();

    for raw_line in text.split('\n') {
        let tokens: Vec<(usize, &str)> = split_line_tokens_with_offsets(raw_line);
        let mut prev_clean: Option<(String, bool)> = None;

        for (idx_in_line, (pos, raw_tok)) in tokens.iter().enumerate() {
            let tok = trim_token_punctuation(raw_tok);
            if tok.is_empty() {
                prev_clean = None;
                continue;
            }

            if is_technical_acronym_token(tok) && !covered_acronyms.contains(&tok.to_ascii_lowercase()) {
                let entry = candidates
                    .entry(tok.to_ascii_lowercase())
                    .or_insert_with(|| KeywordCandidate {
                        display: tok.to_owned(),
                        score: 0,
                        first_pos: *pos,
                        is_multi_word: false,
                    });
                entry.score = (entry.score + 5).min(10);
            }

            let lower = tok.to_ascii_lowercase();
            let valid_content = tok.chars().count() >= 4
                && tok.chars().any(|c| c.is_ascii_alphabetic())
                && !is_stopword(&lower)
                && !is_generic_label(&lower);

            if valid_content {
                let is_mid_cap = idx_in_line > 0 && tok.chars().next().is_some_and(char::is_uppercase);
                let u_entry = unigram_counts
                    .entry(lower.clone())
                    .or_insert_with(|| (tok.to_owned(), 0, *pos));
                u_entry.1 += 1;

                if let Some((prev_tok, prev_cap)) = prev_clean.as_ref() {
                    let bigram_display = format!("{prev_tok} {tok}");
                    let bigram_key = bigram_display.to_ascii_lowercase();
                    let boosted_cap = *prev_cap && is_mid_cap;
                    let b_entry = bigram_counts
                        .entry(bigram_key)
                        .or_insert_with(|| (bigram_display, 0, *pos, boosted_cap));
                    b_entry.1 += 1;
                    b_entry.3 |= boosted_cap;
                }

                prev_clean = Some((tok.to_owned(), is_mid_cap));
            } else {
                prev_clean = None;
            }
        }
    }

    for (key, (display, count, pos, mid_cap)) in bigram_counts {
        if count >= 2 || mid_cap {
            let bonus = (count.min(3) * 2) + if mid_cap { 3 } else { 0 };
            let entry = candidates.entry(key).or_insert_with(|| KeywordCandidate {
                display,
                score: 0,
                first_pos: pos,
                is_multi_word: true,
            });
            entry.score += bonus;
        }
    }

    for (key, (display, count, pos)) in unigram_counts {
        if count >= 2 {
            let bonus = count.min(3) * 2;
            let entry = candidates.entry(key).or_insert_with(|| KeywordCandidate {
                display,
                score: 0,
                first_pos: pos,
                is_multi_word: false,
            });
            entry.score += bonus;
        }
    }
}

fn split_line_tokens_with_offsets(line: &str) -> Vec<(usize, &str)> {
    let mut tokens = Vec::new();
    let mut start: Option<usize> = None;
    for (idx, ch) in line.char_indices() {
        if ch.is_whitespace() {
            if let Some(s) = start.take() {
                tokens.push((s, &line[s..idx]));
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        tokens.push((s, &line[s..]));
    }
    tokens
}

fn trim_token_punctuation(token: &str) -> &str {
    token.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '-' | '/' | '_'))
}

fn clean_candidate_phrase(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '#' | '-'
                    | '*'
                    | '•'
                    | '●'
                    | '○'
                    | '▪'
                    | '▫'
                    | '◦'
                    | '‣'
                    | '➢'
                    | '➤'
                    | '→'
                    | ':'
                    | '"'
                    | '\''
                    | '`'
            )
        })
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_valid_phrase_candidate(phrase: &str, word_range: std::ops::RangeInclusive<usize>) -> bool {
    let char_count = phrase.chars().count();
    if !(2..=55).contains(&char_count) {
        return false;
    }
    let words: Vec<&str> = phrase.split_whitespace().collect();
    if !word_range.contains(&words.len()) {
        return false;
    }
    if words.len() == 1 && is_stopword(&words[0].to_ascii_lowercase()) {
        return false;
    }
    phrase.chars().any(|c| c.is_ascii_alphabetic())
}

fn add_candidate(candidates: &mut HashMap<String, KeywordCandidate>, display: &str, score: i32, first_pos: usize) {
    let cleaned = clean_candidate_phrase(display);
    if cleaned.is_empty() {
        return;
    }
    let key = cleaned.to_ascii_lowercase();
    let is_multi_word = cleaned.split_whitespace().count() > 1;
    let entry = candidates.entry(key).or_insert_with(|| KeywordCandidate {
        display: cleaned,
        score: 0,
        first_pos,
        is_multi_word,
    });
    entry.score += score;
    entry.first_pos = entry.first_pos.min(first_pos);
}

fn phrase_contains_word(phrase_lower: &str, word_lower: &str) -> bool {
    phrase_lower
        .split(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '-' | '/'))
        .any(|part| part == word_lower)
}

fn is_technical_acronym_token(token: &str) -> bool {
    let len = token.chars().count();
    if !(2..=12).contains(&len) {
        return false;
    }
    if matches!(
        token.to_ascii_uppercase().as_str(),
        "II" | "III"
            | "IV"
            | "VI"
            | "VII"
            | "VIII"
            | "IX"
            | "PDF"
            | "DOCX"
            | "PPTX"
            | "PPT"
            | "TXT"
            | "ETC"
            | "URL"
            | "FAQ"
    ) {
        return false;
    }
    let upper_count = token.chars().filter(|c| c.is_ascii_uppercase()).count();
    let has_digit_or_sym = token
        .chars()
        .any(|c| c.is_ascii_digit() || matches!(c, '+' | '/' | '-'));
    upper_count >= 2 || (upper_count >= 1 && has_digit_or_sym && token.chars().any(|c| c.is_ascii_alphabetic()))
}

fn is_generic_label(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "note"
            | "notes"
            | "speaker notes"
            | "example"
            | "examples"
            | "summary"
            | "overview"
            | "introduction"
            | "conclusion"
            | "answer"
            | "ans"
            | "correct answer"
            | "correct option"
            | "key"
            | "question"
            | "hint"
            | "rationale"
            | "explanation"
            | "option"
            | "tip"
            | "warning"
            | "step"
            | "figure"
            | "table"
    ) {
        return true;
    }

    [
        "slide ",
        "page ",
        "chapter ",
        "module ",
        "unit ",
        "section ",
        "lesson ",
        "part ",
        "step ",
        "question ",
        "paragraph ",
    ]
    .iter()
    .any(|prefix| {
        lower.strip_prefix(prefix).is_some_and(|rest| {
            let r = rest.trim();
            !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())
        })
    })
}

fn is_stopword(lower: &str) -> bool {
    matches!(
        lower,
        "about"
            | "above"
            | "across"
            | "after"
            | "again"
            | "against"
            | "almost"
            | "alone"
            | "along"
            | "already"
            | "also"
            | "although"
            | "always"
            | "among"
            | "another"
            | "answer"
            | "around"
            | "because"
            | "become"
            | "becomes"
            | "before"
            | "behind"
            | "being"
            | "below"
            | "between"
            | "beyond"
            | "both"
            | "called"
            | "cannot"
            | "chapter"
            | "could"
            | "course"
            | "defined"
            | "defines"
            | "different"
            | "does"
            | "doing"
            | "down"
            | "during"
            | "each"
            | "either"
            | "enough"
            | "every"
            | "example"
            | "examples"
            | "first"
            | "following"
            | "from"
            | "further"
            | "given"
            | "gives"
            | "have"
            | "having"
            | "here"
            | "however"
            | "important"
            | "include"
            | "includes"
            | "including"
            | "into"
            | "itself"
            | "just"
            | "known"
            | "large"
            | "later"
            | "lesson"
            | "like"
            | "likely"
            | "made"
            | "make"
            | "makes"
            | "many"
            | "means"
            | "might"
            | "module"
            | "more"
            | "most"
            | "much"
            | "must"
            | "need"
            | "needs"
            | "neither"
            | "never"
            | "next"
            | "none"
            | "notes"
            | "often"
            | "only"
            | "other"
            | "others"
            | "otherwise"
            | "over"
            | "page"
            | "pages"
            | "part"
            | "question"
            | "rather"
            | "refers"
            | "same"
            | "second"
            | "section"
            | "several"
            | "should"
            | "since"
            | "slide"
            | "slides"
            | "small"
            | "some"
            | "something"
            | "sometimes"
            | "still"
            | "such"
            | "system"
            | "take"
            | "takes"
            | "than"
            | "that"
            | "their"
            | "them"
            | "then"
            | "there"
            | "these"
            | "they"
            | "thing"
            | "things"
            | "this"
            | "those"
            | "though"
            | "three"
            | "through"
            | "thus"
            | "today"
            | "together"
            | "under"
            | "unit"
            | "until"
            | "used"
            | "uses"
            | "using"
            | "usually"
            | "various"
            | "very"
            | "well"
            | "were"
            | "what"
            | "when"
            | "where"
            | "whereas"
            | "whether"
            | "which"
            | "while"
            | "will"
            | "with"
            | "within"
            | "without"
            | "would"
            | "your"
    )
}

fn detect_analytical_focuses(text: &str) -> Vec<AnalyticalFocus> {
    let lower = text.to_ascii_lowercase();
    let table_rows = text.lines().filter(|line| line.contains(" | ")).count();
    let bullet_lines = text.lines().filter(|line| strip_leading_bullet(line).is_some()).count();

    let mut focuses = Vec::new();

    if table_rows >= 2
        || [
            " vs ",
            " versus ",
            "unlike ",
            "whereas ",
            "compared to",
            "difference between",
            "advantage",
            "disadvantage",
            "trade-off",
            "tradeoff",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        focuses.push(AnalyticalFocus::ComparisonsAndTradeoffs);
    }

    if [
        "causes ",
        "cause ",
        "leads to",
        "results in",
        "prevents ",
        "avoids ",
        "fails",
        "failure",
        "error",
        "bottleneck",
        "deadlock",
        "thrashing",
        "overflow",
        "risk",
        "consequence",
        "triggers",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        focuses.push(AnalyticalFocus::CauseEffectAndFailures);
    }

    if [
        "step 1",
        "phase",
        "stage",
        "cycle",
        "algorithm",
        "workflow",
        "handshake",
        "threshold",
        "policy",
        "strategy",
        "when ",
        "if ",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        focuses.push(AnalyticalFocus::ProcessesAndDecisions);
    }

    if bullet_lines >= 3
        || [
            "types of",
            "categories",
            "components",
            "layers",
            "characteristics",
            "properties",
            "roles",
            "functions",
            "consists of",
        ]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        focuses.push(AnalyticalFocus::ClassificationsAndRoles);
    }

    if focuses.is_empty() {
        focuses.push(AnalyticalFocus::DefinitionsAndDistinctions);
    }

    focuses
}

fn count_chunk_sections(chunk_text: &str) -> usize {
    let mut section_count = 0usize;
    for line in chunk_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if parse_slide_or_page_prefix(&lower).is_some()
            || trimmed.starts_with('#')
            || is_academic_section_heading(trimmed)
        {
            section_count += 1;
        }
    }
    section_count.max(extract_headings_with_offsets(chunk_text).len().min(1))
}

fn count_distinct_content_signals(chunk_text: &str) -> (usize, usize) {
    let mut unique_facts: HashSet<String> = HashSet::new();
    let mut unique_lines: HashSet<String> = HashSet::new();
    let mut distinct_chars = 0usize;

    for raw_line in chunk_text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_bare_container_heading(trimmed) {
            continue;
        }

        let body_for_dedupe = strip_generic_numbered_label(trimmed);
        let normalized_line = body_for_dedupe
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        if body_for_dedupe.chars().count() >= 15 && unique_lines.insert(normalized_line) {
            distinct_chars = distinct_chars.saturating_add(body_for_dedupe.chars().count());
        }

        let is_bullet = strip_leading_bullet(trimmed).is_some();
        let is_numbered = {
            let digits = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
            digits > 0 && trimmed[digits..].chars().next().is_some_and(|c| matches!(c, '.' | ')'))
        };
        let is_fact_candidate = is_bullet
            || is_numbered
            || trimmed.contains(" | ")
            || extract_colon_or_dash_definition(trimmed).is_some()
            || extract_clause_definition(trimmed).is_some();

        if is_fact_candidate {
            let stripped = strip_leading_bullet(trimmed)
                .unwrap_or(trimmed)
                .trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ')'))
                .trim();
            if stripped.chars().count() >= 10 {
                let fact_key = stripped
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_ascii_lowercase();
                unique_facts.insert(fact_key);
            }
        }
    }

    (unique_facts.len(), distinct_chars)
}

fn strip_generic_numbered_label(line: &str) -> &str {
    let lower = line.to_ascii_lowercase();
    for prefix in ["paragraph ", "item ", "note "] {
        if let Some(after_prefix) = lower.strip_prefix(prefix) {
            let digits = after_prefix.bytes().take_while(|b| b.is_ascii_digit()).count();
            if digits > 0 {
                let after_digits = &line[prefix.len() + digits..];
                if let Some(rest) = after_digits.trim_start().strip_prefix(':') {
                    let cleaned = rest.trim_start();
                    if !cleaned.is_empty() {
                        return cleaned;
                    }
                }
            }
        }
    }
    line
}
