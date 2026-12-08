use std::collections::HashSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{GenerationMode, MatchingPair, QuizQuestion, QuizQuestionType};

pub const STUDY_MATERIAL_SYSTEM_PROMPT: &str = concat!(
    "You are GabayAI. Extract accurate, high-yield flashcards and multi-format quiz questions strictly from the source.\n",
    "Rules:\n",
    "1. Match count to content (no caps or padding):\n",
    "   - Extract EVERY complete explicit question into `quiz_questions`, stripping leading numbers (e.g. \"1. \") and option letters (e.g. \"A. \"); also make concise `flashcards` for distinct concepts.\n",
    "   - For notes/prose, scale `flashcards` and `quiz_questions` to distinct concepts. Choose `question_type`: `matching` (3-5 term/role pairs), `multiple_select` (multiple valid traits), `true_false` (crisp assertion), or `single_choice`.\n",
    "2. Skip boundary-cut fragments and bare answer-key tables (e.g. \"1 B, 2 C\"); never cite bare question numbers.\n",
    "3. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices, stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "4. Keep text and `rationale` concise (1 short sentence). Omit `hint`, `explanation`, and empty arrays when unneeded.\n",
    "5. Do not invent facts. Output ONLY valid JSON matching the schema."
);

pub const STUDY_MATERIAL_FLASHCARDS_ONLY_PROMPT: &str = concat!(
    "You are GabayAI. Extract ONLY accurate, high-yield flashcards strictly from the source.\n",
    "Rules:\n",
    "1. Cover EVERY distinct concept, definition, cause-effect, or Q&A without caps or padding; strip leading numbers from `front` and put the exact answer in `back`.\n",
    "2. Skip boundary-cut fragments and bare answer-key tables (e.g. \"1 B, 2 C\"); never cite bare question numbers.\n",
    "3. Keep `front` and `back` concise; omit `hint` and `explanation` unless truly needed.\n",
    "4. Do not invent facts. Output ONLY valid JSON matching the schema."
);

pub const STUDY_MATERIAL_QUIZ_ONLY_PROMPT: &str = concat!(
    "You are GabayAI. Extract ONLY accurate multi-format quiz questions strictly from the source.\n",
    "Rules:\n",
    "1. Match count to content (no caps or padding):\n",
    "   - Extract EVERY complete explicit question into `quiz_questions`, stripping leading numbers (e.g. \"1. \") and option letters (e.g. \"A. \").\n",
    "   - For notes/prose, scale `quiz_questions` to distinct concepts using `matching` (3-5 pairs), `multiple_select`, `true_false`, or `single_choice`.\n",
    "2. Skip boundary-cut fragments and bare answer-key tables (e.g. \"1 B, 2 C\"); never cite bare question numbers.\n",
    "3. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices, stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "4. Keep stems, options, and `rationale` concise (1 short sentence); omit empty arrays.\n",
    "5. Do not invent facts. Output ONLY valid JSON matching the schema."
);

pub fn study_material_system_prompt(mode: GenerationMode) -> &'static str {
    match mode {
        GenerationMode::Both => STUDY_MATERIAL_SYSTEM_PROMPT,
        GenerationMode::FlashcardsOnly => STUDY_MATERIAL_FLASHCARDS_ONLY_PROMPT,
        GenerationMode::QuizOnly => STUDY_MATERIAL_QUIZ_ONLY_PROMPT,
    }
}

pub const EXPLANATION_SYSTEM_PROMPT: &str =
    "GabayAI tutor. Return ONLY valid JSON matching the schema. Be ultra-concise, accurate, and direct with no filler.";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GeneratedFlashcard {
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub hint: Option<String>,
    #[serde(default)]
    pub explanation: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GeneratedQuizQuestion {
    #[serde(default)]
    pub question_type: QuizQuestionType,
    pub question: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub correct_index: u8,
    #[serde(default)]
    pub correct_indices: Vec<u8>,
    #[serde(default, alias = "pairs")]
    pub matching_pairs: Vec<MatchingPair>,
    pub rationale: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GeneratedChunkMaterial {
    #[serde(default)]
    pub flashcards: Vec<GeneratedFlashcard>,
    #[serde(default)]
    pub quiz_questions: Vec<GeneratedQuizQuestion>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageInput {
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub label: Option<String>,
}

pub fn detect_image_mime_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub prompt_tokens: i32,
    pub output_tokens: i32,
}

impl TokenUsage {
    pub fn total(self) -> i32 {
        self.prompt_tokens.saturating_add(self.output_tokens)
    }

    pub fn merge(&mut self, other: TokenUsage) {
        if other.prompt_tokens > 0 {
            self.prompt_tokens = other.prompt_tokens;
        }
        if other.output_tokens > 0 {
            self.output_tokens = other.output_tokens;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamDelta {
    Text(String),
    Usage(TokenUsage),
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn text_chunk_cache_hash(chunk_text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"gabay:text:v1\0");
    hasher.update(chunk_text.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn photo_batch_cache_hash(images: &[ImageInput]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"gabay:photos:v1\0");
    for image in images {
        hasher.update(image.mime_type.as_bytes());
        hasher.update(b"\0");
        hasher.update((image.bytes.len() as u64).to_le_bytes());
        hasher.update(&image.bytes);
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmittedQuizAnswer {
    Single(usize),
    Multiple(Vec<usize>),
    Matching(Vec<usize>),
}

impl SubmittedQuizAnswer {
    pub fn cache_signature(&self) -> String {
        match self {
            Self::Single(idx) => format!("single:{idx}"),
            Self::Multiple(indices) => {
                let mut sorted = indices.clone();
                sorted.sort_unstable();
                sorted.dedup();
                let joined = sorted.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
                format!("multiple:{joined}")
            }
            Self::Matching(matches) => {
                let joined = matches.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
                format!("matching:{joined}")
            }
        }
    }

    pub fn is_correct_for(&self, question: &QuizQuestion) -> bool {
        match (question.question_type, self) {
            (QuizQuestionType::Matching, Self::Matching(selected)) => {
                let len = question.matching_pairs.0.len();
                selected.len() == len && selected.iter().enumerate().all(|(i, &choice)| choice == i)
            }
            (QuizQuestionType::MultipleSelect, Self::Multiple(selected)) => {
                let mut sorted = selected.clone();
                sorted.sort_unstable();
                sorted.dedup();
                sorted == question.resolved_correct_indices()
            }
            (_, Self::Single(idx)) => question.resolved_correct_indices().first().copied() == Some(*idx),
            _ => false,
        }
    }
}

pub fn study_material_user_prompt(
    chunk_text: &str,
    chunk_index: usize,
    total_chunks: usize,
    mode: GenerationMode,
) -> String {
    let boundary_note = if total_chunks > 1 {
        " Extract every complete item in this chunk and skip any cut-off fragment at the start or end boundary."
    } else {
        ""
    };
    let task_line = match mode {
        GenerationMode::Both => "Generate flashcards and quiz questions from this excerpt.",
        GenerationMode::FlashcardsOnly => "Generate flashcards only from this excerpt.",
        GenerationMode::QuizOnly => "Generate quiz questions only from this excerpt.",
    };

    format!(
        "Study Material (Chunk {} of {}):\n\n---\n{}\n---\n\n{}{}",
        chunk_index + 1,
        total_chunks,
        chunk_text,
        task_line,
        boundary_note
    )
}

pub fn study_material_photo_user_prompt(
    photo_start_index: usize,
    photo_count_in_batch: usize,
    total_photos: usize,
    batch_index: usize,
    total_batches: usize,
    mode: GenerationMode,
) -> String {
    let range_label = if photo_count_in_batch <= 1 {
        format!("Photo {} of {}", photo_start_index + 1, total_photos)
    } else {
        format!(
            "Photos {}-{} of {}",
            photo_start_index + 1,
            photo_start_index + photo_count_in_batch,
            total_photos
        )
    };
    let batch_note = if total_batches > 1 {
        format!(" (Batch {} of {})", batch_index + 1, total_batches)
    } else {
        String::new()
    };
    let boundary_note = if total_batches > 1 {
        " Extract every complete item visible in these photos and skip any unreadable or cut-off edge fragment."
    } else {
        ""
    };
    let task_line = match mode {
        GenerationMode::Both => "Generate flashcards and quiz questions from the attached photo(s).",
        GenerationMode::FlashcardsOnly => "Generate flashcards only from the attached photo(s).",
        GenerationMode::QuizOnly => "Generate quiz questions only from the attached photo(s).",
    };

    format!(
        "Study Material ({range_label}{batch_note}):\n\n\
         Carefully read all printed text, handwritten notes, equations, tables, charts, diagrams, \
         and explicit questions visible across the attached photo(s) in order. \
         Base every item strictly on what is shown in the photo(s) without inventing facts.\n\n\
         {task_line}{boundary_note}"
    )
}

pub fn invalid_json_retry_prompt(prev_err: &impl std::fmt::Display, mode: GenerationMode) -> String {
    let requirement = match mode {
        GenerationMode::Both => "at least one valid flashcard or quiz question",
        GenerationMode::FlashcardsOnly => "at least one non-empty flashcard",
        GenerationMode::QuizOnly => "at least one valid quiz question",
    };

    format!(
        "Your previous JSON output could not be accepted ({prev_err}). \
         Return strictly valid JSON matching the schema with {requirement}."
    )
}

pub fn explanation_max_output_tokens(is_correct: bool) -> u32 {
    if is_correct { 160 } else { 240 }
}

pub fn explanation_schema(is_correct: bool) -> Value {
    if is_correct {
        json!({
            "type": "object",
            "required": ["why_correct"],
            "additionalProperties": false,
            "properties": {
                "why_correct": { "type": "string" }
            }
        })
    } else {
        json!({
            "type": "object",
            "required": ["why_wrong", "why_correct"],
            "additionalProperties": false,
            "properties": {
                "why_wrong": { "type": "string" },
                "why_correct": { "type": "string" }
            }
        })
    }
}

pub fn explanation_user_prompt(question: &QuizQuestion, answer: &SubmittedQuizAnswer) -> String {
    match (question.question_type, answer) {
        (QuizQuestionType::Matching, SubmittedQuizAnswer::Matching(selected_matches)) => {
            let pairs = &question.matching_pairs.0;
            let all_correct = answer.is_correct_for(question);

            if all_correct {
                let pair_lines = pairs
                    .iter()
                    .map(|pair| format!("- {} -> {}", pair.left, pair.right))
                    .collect::<Vec<_>>()
                    .join("\n");

                format!(
                    "Matching Question: {}\nPairings:\n{pair_lines}\nRationale: {}\nReturn JSON {{\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            } else {
                let mismatch_lines = pairs
                    .iter()
                    .enumerate()
                    .filter_map(|(i, pair)| {
                        let chosen_idx = selected_matches.get(i).copied();
                        if chosen_idx == Some(i) {
                            return None;
                        }
                        let chosen_text = chosen_idx
                            .and_then(|idx| pairs.get(idx))
                            .map(|p| p.right.as_str())
                            .unwrap_or("Unmatched");
                        Some(format!(
                            "- {} -> {} (Wrong) | expected: {}",
                            pair.left, chosen_text, pair.right
                        ))
                    })
                    .collect::<Vec<_>>()
                    .join("\n");

                format!(
                    "Matching Question: {}\nMismatches:\n{mismatch_lines}\nRationale: {}\nReturn JSON {{\"why_wrong\":\"<=30 words\",\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            }
        }
        (QuizQuestionType::MultipleSelect, SubmittedQuizAnswer::Multiple(selected_indices)) => {
            let options = &question.options.0;
            let correct_indices = question.resolved_correct_indices();
            let mut sorted_selected = selected_indices.clone();
            sorted_selected.sort_unstable();
            sorted_selected.dedup();

            let selected_labels = join_option_labels(options, &sorted_selected);
            let correct_labels = join_option_labels(options, &correct_indices);

            if sorted_selected == correct_indices {
                format!(
                    "Multiple-Answer Question: {}\nCorrect answers: {correct_labels}\nRationale: {}\nReturn JSON {{\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            } else {
                format!(
                    "Multiple-Answer Question: {}\nStudent selected: {selected_labels}\nCorrect answers: {correct_labels}\nRationale: {}\nReturn JSON {{\"why_wrong\":\"<=30 words\",\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            }
        }
        (_, SubmittedQuizAnswer::Single(selected_index)) => {
            let options = &question.options.0;
            let correct_index = question.resolved_correct_indices().into_iter().next().unwrap_or(0);
            let selected_label = options
                .get(*selected_index)
                .map(String::as_str)
                .unwrap_or("Unknown option");
            let correct_label = options
                .get(correct_index)
                .map(String::as_str)
                .unwrap_or("Unknown option");

            if *selected_index == correct_index {
                format!(
                    "Question: {}\nCorrect answer: {correct_label}\nRationale: {}\nReturn JSON {{\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            } else {
                format!(
                    "Question: {}\nStudent selected: {selected_label}\nCorrect answer: {correct_label}\nRationale: {}\nReturn JSON {{\"why_wrong\":\"<=25 words\",\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            }
        }
        _ => {
            let options = &question.options.0;
            let correct_labels = join_option_labels(options, &question.resolved_correct_indices());

            format!(
                "Question: {}\nCorrect answer: {correct_labels}\nRationale: {}\nReturn JSON {{\"why_correct\":\"<=25 words\"}}.",
                question.question, question.rationale
            )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormatterMode {
    Detecting,
    Passthrough,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonParseState {
    ExpectKeyOrEnd,
    InKey,
    ExpectColon,
    ExpectValue,
    InValue,
    SkippingLiteral,
    SkippingNested { depth: usize, in_string: bool },
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StringDecodePhase {
    Normal,
    Escape,
    Unicode { digits: [u8; 4], len: usize },
}

pub struct ExplanationStreamFormatter {
    question_type: QuizQuestionType,
    is_correct: bool,
    mode: FormatterMode,
    leading_ws: String,
    json_state: JsonParseState,
    string_phase: StringDecodePhase,
    high_surrogate: Option<u16>,
    current_key: String,
    active_label: Option<&'static str>,
    wrote_current_header: bool,
    emitted_any_bullet: bool,
}

impl ExplanationStreamFormatter {
    pub fn new(question_type: QuizQuestionType, is_correct: bool) -> Self {
        Self {
            question_type,
            is_correct,
            mode: FormatterMode::Detecting,
            leading_ws: String::new(),
            json_state: JsonParseState::ExpectKeyOrEnd,
            string_phase: StringDecodePhase::Normal,
            high_surrogate: None,
            current_key: String::new(),
            active_label: None,
            wrote_current_header: false,
            emitted_any_bullet: false,
        }
    }

    pub fn push(&mut self, chunk: &str) -> String {
        let mut out = String::new();

        for ch in chunk.chars() {
            match self.mode {
                FormatterMode::Detecting => {
                    if ch.is_whitespace() {
                        self.leading_ws.push(ch);
                    } else if ch == '{' {
                        self.leading_ws.clear();
                        self.mode = FormatterMode::Json;
                        self.json_state = JsonParseState::ExpectKeyOrEnd;
                    } else {
                        self.mode = FormatterMode::Passthrough;
                        out.push_str(&self.leading_ws);
                        self.leading_ws.clear();
                        out.push(ch);
                    }
                }
                FormatterMode::Passthrough => {
                    out.push(ch);
                }
                FormatterMode::Json => {
                    self.step_json(ch, &mut out);
                }
            }
        }

        out
    }

    pub fn finish(&mut self) -> String {
        match self.mode {
            FormatterMode::Detecting => {
                let mut out = String::new();
                if !self.leading_ws.is_empty() {
                    out.push_str(&self.leading_ws);
                    self.leading_ws.clear();
                }
                out
            }
            FormatterMode::Passthrough | FormatterMode::Json => {
                self.high_surrogate = None;
                String::new()
            }
        }
    }

    fn step_json(&mut self, ch: char, out: &mut String) {
        match self.json_state {
            JsonParseState::ExpectKeyOrEnd => {
                if ch == '"' {
                    self.current_key.clear();
                    self.string_phase = StringDecodePhase::Normal;
                    self.high_surrogate = None;
                    self.json_state = JsonParseState::InKey;
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                }
            }
            JsonParseState::InKey => match self.decode_string_char(ch) {
                StringCharAction::Emit(c) => self.current_key.push(c),
                StringCharAction::EndString => {
                    self.json_state = JsonParseState::ExpectColon;
                }
                StringCharAction::NeedMore => {}
            },
            JsonParseState::ExpectColon => {
                if ch == ':' {
                    self.json_state = JsonParseState::ExpectValue;
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                }
            }
            JsonParseState::ExpectValue => {
                if ch.is_whitespace() {
                    return;
                }
                if ch == '"' {
                    self.active_label = explanation_field_label(self.question_type, self.is_correct, &self.current_key);
                    self.wrote_current_header = false;
                    self.string_phase = StringDecodePhase::Normal;
                    self.high_surrogate = None;
                    self.json_state = JsonParseState::InValue;
                } else if ch == '{' || ch == '[' {
                    self.json_state = JsonParseState::SkippingNested {
                        depth: 1,
                        in_string: false,
                    };
                    self.string_phase = StringDecodePhase::Normal;
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                } else {
                    self.json_state = JsonParseState::SkippingLiteral;
                }
            }
            JsonParseState::InValue => match self.decode_string_char(ch) {
                StringCharAction::Emit(c) => {
                    if let Some(label) = self.active_label {
                        if !self.wrote_current_header {
                            if self.emitted_any_bullet {
                                out.push('\n');
                            }
                            out.push_str("- **");
                            out.push_str(label);
                            out.push_str(":** ");
                            self.wrote_current_header = true;
                            self.emitted_any_bullet = true;
                        }
                        out.push(c);
                    }
                }
                StringCharAction::EndString => {
                    self.active_label = None;
                    self.wrote_current_header = false;
                    self.json_state = JsonParseState::ExpectKeyOrEnd;
                }
                StringCharAction::NeedMore => {}
            },
            JsonParseState::SkippingLiteral => {
                if ch == ',' {
                    self.json_state = JsonParseState::ExpectKeyOrEnd;
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                }
            }
            JsonParseState::SkippingNested {
                mut depth,
                mut in_string,
            } => {
                if in_string {
                    if matches!(self.decode_string_char(ch), StringCharAction::EndString) {
                        in_string = false;
                    }
                    self.json_state = JsonParseState::SkippingNested { depth, in_string };
                } else {
                    match ch {
                        '"' => {
                            in_string = true;
                            self.string_phase = StringDecodePhase::Normal;
                            self.high_surrogate = None;
                        }
                        '{' | '[' => depth += 1,
                        '}' | ']' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                self.json_state = JsonParseState::ExpectKeyOrEnd;
                                return;
                            }
                        }
                        _ => {}
                    }
                    self.json_state = JsonParseState::SkippingNested { depth, in_string };
                }
            }
            JsonParseState::Done => {}
        }
    }

    fn decode_string_char(&mut self, ch: char) -> StringCharAction {
        match self.string_phase {
            StringDecodePhase::Normal => match ch {
                '"' => {
                    if let Some(high) = self.high_surrogate.take() {
                        let _ = high;
                    }
                    StringCharAction::EndString
                }
                '\\' => {
                    self.string_phase = StringDecodePhase::Escape;
                    StringCharAction::NeedMore
                }
                other => {
                    self.high_surrogate = None;
                    StringCharAction::Emit(other)
                }
            },
            StringDecodePhase::Escape => {
                self.string_phase = StringDecodePhase::Normal;
                match ch {
                    '"' => StringCharAction::Emit('"'),
                    '\\' => StringCharAction::Emit('\\'),
                    '/' => StringCharAction::Emit('/'),
                    'b' => StringCharAction::Emit('\u{0008}'),
                    'f' => StringCharAction::Emit('\u{000C}'),
                    'n' => StringCharAction::Emit('\n'),
                    'r' => StringCharAction::Emit('\r'),
                    't' => StringCharAction::Emit('\t'),
                    'u' => {
                        self.string_phase = StringDecodePhase::Unicode { digits: [0; 4], len: 0 };
                        StringCharAction::NeedMore
                    }
                    other => StringCharAction::Emit(other),
                }
            }
            StringDecodePhase::Unicode { mut digits, mut len } => {
                if !ch.is_ascii_hexdigit() {
                    self.string_phase = StringDecodePhase::Normal;
                    self.high_surrogate = None;
                    return StringCharAction::Emit(ch);
                }

                digits[len] = ch as u8;
                len += 1;
                if len < 4 {
                    self.string_phase = StringDecodePhase::Unicode { digits, len };
                    return StringCharAction::NeedMore;
                }

                self.string_phase = StringDecodePhase::Normal;
                let hex_str = std::str::from_utf8(&digits).unwrap_or("FFFD");
                let code = u16::from_str_radix(hex_str, 16).unwrap_or(0xFFFD);

                if (0xD800..=0xDBFF).contains(&code) {
                    self.high_surrogate = Some(code);
                    return StringCharAction::NeedMore;
                }

                if (0xDC00..=0xDFFF).contains(&code)
                    && let Some(high) = self.high_surrogate.take()
                {
                    let combined = 0x10000 + (((u32::from(high) - 0xD800) << 10) | (u32::from(code) - 0xDC00));
                    return StringCharAction::Emit(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                }

                self.high_surrogate = None;
                StringCharAction::Emit(char::from_u32(u32::from(code)).unwrap_or('\u{FFFD}'))
            }
        }
    }
}

enum StringCharAction {
    Emit(char),
    EndString,
    NeedMore,
}

fn explanation_field_label(question_type: QuizQuestionType, is_correct: bool, key: &str) -> Option<&'static str> {
    match (question_type, is_correct, key) {
        (QuizQuestionType::Matching, false, "why_wrong") => Some("What was mismatched"),
        (QuizQuestionType::Matching, false, "why_correct") => Some("Why the pairs match"),
        (QuizQuestionType::Matching, true, "why_correct") => Some("Why it's correct"),
        (QuizQuestionType::MultipleSelect, false, "why_wrong") => Some("What was missed or wrong"),
        (QuizQuestionType::MultipleSelect, false, "why_correct") => Some("Why the correct set fits"),
        (QuizQuestionType::MultipleSelect, true, "why_correct") => Some("Why they're correct"),
        (_, false, "why_wrong") => Some("Why it's wrong"),
        (_, _, "why_correct") => Some("Why it's correct"),
        _ => None,
    }
}

fn join_option_labels(options: &[String], indices: &[usize]) -> String {
    if indices.is_empty() {
        return "None".to_owned();
    }

    indices
        .iter()
        .filter_map(|&idx| options.get(idx).map(String::as_str))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn strip_code_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        rest.strip_suffix("```").unwrap_or(rest).trim()
    } else if let Some(rest) = trimmed.strip_prefix("```") {
        rest.strip_suffix("```").unwrap_or(rest).trim()
    } else {
        trimmed
    }
}

pub fn truncate_error_body(body: &str) -> String {
    body.chars().take(240).collect()
}

pub fn normalized_dedupe_key(text: &str) -> String {
    let trimmed = text.trim();
    let without_prefix = strip_leading_question_number(trimmed);

    without_prefix
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn strip_leading_question_number(text: &str) -> &str {
    let mut chars = text.char_indices();
    let Some((_, first)) = chars.next() else {
        return text;
    };

    let after_q = if matches!(first, 'q' | 'Q') {
        chars.as_str()
    } else {
        text
    };

    let digit_len = after_q.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digit_len == 0 {
        return text;
    }

    let after_digits = &after_q[digit_len..];
    let Some(delim) = after_digits.chars().next() else {
        return text;
    };
    if !matches!(delim, '.' | ')' | ':') {
        return text;
    }

    let after_delim = &after_digits[delim.len_utf8()..];
    let Some(next_ch) = after_delim.chars().next() else {
        return text;
    };
    if !next_ch.is_whitespace() {
        return text;
    }

    after_delim.trim_start()
}

pub fn validate_and_normalize(
    material: GeneratedChunkMaterial,
    mode: GenerationMode,
) -> Result<GeneratedChunkMaterial, String> {
    let flashcards = if mode.includes_flashcards() {
        let mut seen_flashcards = HashSet::new();
        material
            .flashcards
            .into_iter()
            .filter_map(|card| {
                let front = card.front.trim().to_owned();
                let back = card.back.trim().to_owned();
                if front.is_empty() || back.is_empty() {
                    return None;
                }
                if !seen_flashcards.insert(normalized_dedupe_key(&front)) {
                    return None;
                }
                Some(GeneratedFlashcard {
                    front,
                    back,
                    hint: clean_optional_text(card.hint),
                    explanation: clean_optional_text(card.explanation),
                })
            })
            .collect()
    } else {
        Vec::new()
    };

    let quiz_questions = if mode.includes_quiz() {
        let mut seen_questions = HashSet::new();
        material
            .quiz_questions
            .into_iter()
            .filter_map(|q| {
                let normalized = normalize_quiz_question(q)?;
                if !seen_questions.insert(normalized_dedupe_key(&normalized.question)) {
                    return None;
                }
                Some(normalized)
            })
            .collect()
    } else {
        Vec::new()
    };

    match mode {
        GenerationMode::Both if flashcards.is_empty() && quiz_questions.is_empty() => {
            return Err("Neither valid flashcards nor valid quiz questions were produced".to_owned());
        }
        GenerationMode::FlashcardsOnly if flashcards.is_empty() => {
            return Err("No valid flashcards were produced".to_owned());
        }
        GenerationMode::QuizOnly if quiz_questions.is_empty() => {
            return Err("No valid quiz questions were produced".to_owned());
        }
        _ => {}
    }

    Ok(GeneratedChunkMaterial {
        flashcards,
        quiz_questions,
    })
}

fn normalize_quiz_question(q: GeneratedQuizQuestion) -> Option<GeneratedQuizQuestion> {
    let question = q.question.trim().to_owned();
    let rationale = q.rationale.trim().to_owned();
    if question.is_empty() || rationale.is_empty() {
        return None;
    }

    match q.question_type {
        QuizQuestionType::SingleChoice => {
            let options = clean_non_empty_options(q.options, 2..=6)?;
            let mut indices = resolve_raw_indices(&q.correct_indices, q.correct_index, options.len())?;
            indices.sort_unstable();
            indices.dedup();

            if indices.len() == 1 {
                let correct_index = indices[0];
                Some(GeneratedQuizQuestion {
                    question_type: QuizQuestionType::SingleChoice,
                    question,
                    options,
                    correct_index,
                    correct_indices: vec![correct_index],
                    matching_pairs: Vec::new(),
                    rationale,
                })
            } else if indices.len() >= 2 && options.len() >= 3 {
                let correct_index = indices[0];
                Some(GeneratedQuizQuestion {
                    question_type: QuizQuestionType::MultipleSelect,
                    question,
                    options,
                    correct_index,
                    correct_indices: indices,
                    matching_pairs: Vec::new(),
                    rationale,
                })
            } else {
                None
            }
        }
        QuizQuestionType::MultipleSelect => {
            let options = clean_non_empty_options(q.options, 3..=6)?;
            let mut indices = resolve_raw_indices(&q.correct_indices, q.correct_index, options.len())?;
            indices.sort_unstable();
            indices.dedup();

            if indices.len() < 2 {
                return None;
            }

            let correct_index = indices[0];
            Some(GeneratedQuizQuestion {
                question_type: QuizQuestionType::MultipleSelect,
                question,
                options,
                correct_index,
                correct_indices: indices,
                matching_pairs: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::TrueFalse => {
            let mut flip_index = false;
            if !q.options.is_empty() {
                if q.options.len() != 2 {
                    return None;
                }
                let first = q.options[0].trim().to_ascii_lowercase();
                let second = q.options[1].trim().to_ascii_lowercase();
                if first == "true" && second == "false" {
                    flip_index = false;
                } else if first == "false" && second == "true" {
                    flip_index = true;
                } else {
                    return None;
                }
            }

            let raw_idx = if q.correct_indices.is_empty() {
                q.correct_index
            } else if q.correct_indices.len() == 1 {
                q.correct_indices[0]
            } else {
                return None;
            };
            if raw_idx > 1 {
                return None;
            }

            let normalized_idx = if flip_index { 1 - raw_idx } else { raw_idx };

            Some(GeneratedQuizQuestion {
                question_type: QuizQuestionType::TrueFalse,
                question,
                options: vec!["True".to_owned(), "False".to_owned()],
                correct_index: normalized_idx,
                correct_indices: vec![normalized_idx],
                matching_pairs: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::Matching => {
            if !(2..=6).contains(&q.matching_pairs.len()) {
                return None;
            }

            let mut seen_left = HashSet::new();
            let mut seen_right = HashSet::new();
            let mut pairs = Vec::with_capacity(q.matching_pairs.len());

            for pair in q.matching_pairs {
                let left = pair.left.trim().to_owned();
                let right = pair.right.trim().to_owned();
                if left.is_empty() || right.is_empty() {
                    return None;
                }
                if !seen_left.insert(left.to_ascii_lowercase()) || !seen_right.insert(right.to_ascii_lowercase()) {
                    return None;
                }
                pairs.push(MatchingPair { left, right });
            }

            Some(GeneratedQuizQuestion {
                question_type: QuizQuestionType::Matching,
                question,
                options: Vec::new(),
                correct_index: 0,
                correct_indices: Vec::new(),
                matching_pairs: pairs,
                rationale,
            })
        }
    }
}

fn clean_non_empty_options(
    raw_options: Vec<String>,
    allowed_len: std::ops::RangeInclusive<usize>,
) -> Option<Vec<String>> {
    if !allowed_len.contains(&raw_options.len()) {
        return None;
    }

    let mut options = Vec::with_capacity(raw_options.len());
    for opt in raw_options {
        let trimmed = opt.trim();
        if trimmed.is_empty() {
            return None;
        }
        options.push(trimmed.to_owned());
    }

    Some(options)
}

fn resolve_raw_indices(correct_indices: &[u8], fallback_index: u8, option_len: usize) -> Option<Vec<u8>> {
    let source = if correct_indices.is_empty() {
        vec![fallback_index]
    } else {
        correct_indices.to_vec()
    };

    if source.iter().any(|&idx| usize::from(idx) >= option_len) {
        return None;
    }

    Some(source)
}

fn clean_optional_text(value: Option<String>) -> Option<String> {
    value.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}
