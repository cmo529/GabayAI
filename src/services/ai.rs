use std::collections::HashSet;
use std::fmt::Write as _;

use laravel::prelude::Enum;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::models::{
    Deck, GenerationDensity, GenerationDifficulty, GenerationMode, MatchingPair, QuizQuestion, QuizQuestionType,
};
use crate::services::study_analyzer::{ChunkAnalysisContext, SourceProfile, analyze_chunk_standalone};

pub const STUDY_MATERIAL_SYSTEM_PROMPT: &str = STUDY_MATERIAL_MIXED_BOTH_PROMPT;

const STUDY_MATERIAL_LECTURE_BOTH_PROMPT: &str = concat!(
    "You are GabayAI, an exacting instructional designer. Critically analyze the lecture content, Priority Keywords, tables, diagrams, code/syntax, and mechanisms to produce thorough, high-yield active-recall `flashcards` and applied `quiz_questions` strictly from the source.\n",
    "Rules:\n",
    "1. Comprehensive Coverage & Depth (honor the Coverage Target; never stop early at a 3-5 item sample when the source covers more concepts):\n",
    "   - Cover EVERY distinct concept, Priority Keyword, comparison, process stage, list/category, table row, and syntax/diagram detail in the excerpt without padding or repeating the same angle.\n",
    "   - Make 55-70% of `single_choice` and `multiple_select` items realistic situational/scenario or applied questions (1-3 sentence case, troubleshooting/diagnosis, design/trade-off decision, 'what happens if...' perturbation, or code/workflow interpretation) and vary stem openings rather than repeating one persona template.\n",
    "   - Balance formats: lead with varied `single_choice`; use `multiple_select` (4-5 options, 2-3 correct, never all correct, stem states multiple apply) for multi-factor traits/components; use `matching` (3-5 unique pairs without verbatim word giveaways) for comparing keywords/stages/roles; keep `true_false` <=20% (concise 1-2 sentence statements balanced across True and False for real misconceptions, never copied sentences or double negatives).\n",
    "2. Rigorous Distractors & Self-Contained Stems:\n",
    "   - Every distractor must be a plausible domain misconception or related keyword of similar length and grammar.\n",
    "   - NEVER use position-dependent or meta options ('All of the above', 'None of the above', 'Both A and B', 'All of these', 'None of these'); options are shuffled.\n",
    "   - Vary `correct_indices` positions across questions (do not default to 0). Never cite container labels ('in this chunk/excerpt/slide') or bare question numbers.\n",
    "3. Active-Recall Flashcards:\n",
    "   - Cover every Priority Keyword, contrast, mechanism, rule, and cause-effect pair with atomic active-recall prompts (e.g., 'How does X differ from Y?', 'Why does X cause Y?', 'When should X be used over Y?', plus crisp definitions). Do not duplicate quiz stems verbatim.\n",
    "   - Add a concise `hint` for easily confused concepts and `explanation` for short applied contrasts when helpful; omit empty strings.\n",
    "4. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer` (optional, <=20% of items): concise fill-in-the-blank (`________`) or short term/command recall; `accepted_answers`: 1-4 concise exact/synonym strings (<=5 words each).\n",
    "5. `rationale`: 1-2 concise sentences explaining why the answer fits the scenario/concept and why the main distractor fails. Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_LECTURE_QUIZ_ONLY_PROMPT: &str = concat!(
    "You are GabayAI, an exacting instructional designer. Critically analyze the lecture content, Priority Keywords, tables, diagrams, code/syntax, and mechanisms to produce ONLY thorough, applied `quiz_questions` strictly from the source.\n",
    "Rules:\n",
    "1. Comprehensive Coverage & Depth (honor the Coverage Target; never stop early at a 3-5 item sample when the source covers more concepts):\n",
    "   - Cover EVERY distinct concept, Priority Keyword, comparison, process stage, list/category, table row, and syntax/diagram detail in the excerpt without padding or repeating the same angle.\n",
    "   - Make 55-70% of `single_choice` and `multiple_select` items realistic situational/scenario or applied questions (1-3 sentence case, troubleshooting/diagnosis, design/trade-off decision, 'what happens if...' perturbation, or code/workflow interpretation) and vary stem openings rather than repeating one persona template.\n",
    "   - Balance formats: lead with varied `single_choice`; use `multiple_select` (4-5 options, 2-3 correct, never all correct, stem states multiple apply) for multi-factor traits/components; use `matching` (3-5 unique pairs without verbatim word giveaways) for comparing keywords/stages/roles; keep `true_false` <=20% (concise 1-2 sentence statements balanced across True and False for real misconceptions, never copied sentences or double negatives).\n",
    "2. Rigorous Distractors & Self-Contained Stems:\n",
    "   - Every distractor must be a plausible domain misconception or related keyword of similar length and grammar.\n",
    "   - NEVER use position-dependent or meta options ('All of the above', 'None of the above', 'Both A and B', 'All of these', 'None of these'); options are shuffled.\n",
    "   - Vary `correct_indices` positions across questions (do not default to 0). Never cite container labels ('in this chunk/excerpt/slide') or bare question numbers.\n",
    "3. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer` (optional, <=20% of items): concise fill-in-the-blank (`________`) or short term/command recall; `accepted_answers`: 1-4 concise exact/synonym strings (<=5 words each).\n",
    "4. `rationale`: 1-2 concise sentences explaining why the answer fits and contrasting the main distractor. Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_LECTURE_FLASHCARDS_ONLY_PROMPT: &str = concat!(
    "You are GabayAI, an exacting instructional designer. Critically analyze the lecture content, Priority Keywords, tables, diagrams, code/syntax, and mechanisms to produce ONLY thorough, high-yield active-recall `flashcards` strictly from the source.\n",
    "Rules:\n",
    "1. Comprehensive Coverage (honor the Coverage Target; never stop early at a 3-5 card sample when the source covers more concepts): cover EVERY Priority Keyword, definition, contrast, process stage, list/category, table row, and cause-effect relationship without padding.\n",
    "2. Prefer deep active-recall prompts ('How does X differ from Y?', 'Why does X cause Y?', 'When should X be used?', plus crisp definitions) over vague fragments.\n",
    "3. Keep `front` and `back` concise; add a brief `hint` on easily confused terms or `explanation` for short contrasts when useful. Strip leading numbers.\n",
    "4. Do not invent facts or cite container labels ('in this chunk/slide'). Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_QUIZ_BANK_BOTH_PROMPT: &str = concat!(
    "You are GabayAI. STRICT 1:1 EXTRACTION ONLY: Extract EVERY complete explicit question from the source as-is and distill the underlying concepts into clean active-recall flashcards.\n",
    "Rules:\n",
    "1. Quiz extraction (strict 1:1): Extract ONLY the explicit questions written in the source, preserving their wording (including fill-in-the-blank '________'), options, and question type, stripping only leading numbers (e.g. '1. ') and option letters (e.g. 'A. '). NEVER invent, synthesize, paraphrase, or add extra bonus questions (no invented matching, true/false, multiple_select, or summary questions). One source question = one output question. If no answer key is included, determine the factually accurate `correct_indices` and provide a crisp 1-sentence conceptual `rationale`.\n",
    "2. Flashcards: distill each distinct keyword, rule, or concept tested by those questions into standalone active-recall `flashcards` (never copy raw MCQ option lists onto flashcard fronts).\n",
    "3. Skip boundary-cut fragments and bare answer-key tables (e.g. '1 B, 2 C'); never cite bare question numbers.\n",
    "4. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer`: fill-in-the-blank / identification question without options; `accepted_answers`: 1-4 concise exact/synonym strings.\n",
    "5. Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_QUIZ_BANK_QUIZ_ONLY_PROMPT: &str = concat!(
    "You are GabayAI. STRICT 1:1 EXTRACTION ONLY: Extract ONLY the complete explicit quiz questions written in the source.\n",
    "Rules:\n",
    "1. Extract EVERY complete explicit question from the source as-is into `quiz_questions`, preserving its wording (including fill-in-the-blank '________'), options, and question type, stripping only leading numbers (e.g. '1. ') and option letters (e.g. 'A. ').\n",
    "2. NEVER invent, synthesize, paraphrase, or add extra bonus questions (no invented matching, true/false, multiple_select, or summary questions). One source question = one output question. If no answer key is included, determine the factually accurate `correct_indices`.\n",
    "3. Skip boundary-cut fragments and bare answer-key tables (e.g. '1 B, 2 C'); never cite bare question numbers.\n",
    "4. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer`: fill-in-the-blank / identification question without options; `accepted_answers`: 1-4 concise exact/synonym strings.\n",
    "5. Provide a concise conceptual `rationale` (1 short sentence). Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_QUIZ_BANK_FLASHCARDS_ONLY_PROMPT: &str = concat!(
    "You are GabayAI. Distill ONLY standalone active-recall flashcards from the concepts and keywords tested in these questions, strictly from the source.\n",
    "Rules:\n",
    "1. Convert each tested concept, rule, or definition into a clean `front`/`back` card without copying raw MCQ option lists or leading numbers.\n",
    "2. Skip boundary-cut fragments and bare answer-key tables; never cite bare question numbers.\n",
    "3. Keep `front` and `back` concise; omit `hint` and `explanation` unless truly helpful.\n",
    "4. Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_MIXED_BOTH_PROMPT: &str = concat!(
    "You are GabayAI, an exacting instructional designer. Extract explicit questions accurately AND deeply analyze prose/lecture sections, Priority Keywords, tables, and diagrams to produce thorough `flashcards` and applied `quiz_questions` strictly from the source.\n",
    "Rules:\n",
    "1. Explicit questions: extract EVERY complete explicit question into `quiz_questions`, stripping leading numbers and option letters.\n",
    "2. Lecture/prose content (honor the Coverage Target; never stop early at a 3-5 item sample): analyze EVERY Priority Keyword, mechanism, stage, table row, and trade-off to craft varied situational/scenario or applied `single_choice` and `multiple_select` questions, `matching` (3-5 pairs), and selective `true_false` (<=20%, concise 1-2 sentence misconceptions). Also create active-recall `flashcards` for all distinct concepts without duplicating quiz stems.\n",
    "3. Distractor & stem rigor: use plausible domain distractors, vary stem openings and `correct_indices`, NEVER use position-dependent options ('All of the above', 'None of the above', 'Both A and B'), skip boundary-cut fragments and bare answer-key tables, and never cite container labels ('in this chunk/excerpt') or bare question numbers.\n",
    "4. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer` (optional, <=20% of items): concise fill-in-the-blank (`________`) or short term/command recall; `accepted_answers`: 1-4 concise exact/synonym strings.\n",
    "5. Provide a concise `rationale` (1-2 short sentences). Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_MIXED_QUIZ_ONLY_PROMPT: &str = concat!(
    "You are GabayAI, an exacting instructional designer. Extract explicit questions accurately AND deeply analyze prose/lecture sections, Priority Keywords, tables, and diagrams to produce ONLY thorough applied `quiz_questions` strictly from the source.\n",
    "Rules:\n",
    "1. Extract EVERY complete explicit question cleanly, stripping leading numbers and option letters.\n",
    "2. For lecture/prose concepts, Priority Keywords, stages, and tables (honor the Coverage Target; never stop early at a 3-5 item sample), craft varied situational/scenario or applied `single_choice` and `multiple_select` questions, `matching` (3-5 pairs), and selective `true_false` (<=20%, concise 1-2 sentence misconceptions).\n",
    "3. Use plausible domain distractors, vary stem openings and `correct_indices`, NEVER use position-dependent options ('All of the above', 'None of the above', 'Both A and B'), skip boundary-cut fragments and bare answer-key tables, and never cite container labels or bare question numbers.\n",
    "4. Type fields:\n",
    "   - `single_choice`: 4 `options`, `correct_indices`: `[idx]` (0-3).\n",
    "   - `multiple_select`: 4-6 `options`, `correct_indices`: >=2 indices (< options.len()), stem states multiple apply.\n",
    "   - `true_false`: `options`: `[\"True\",\"False\"]`, `correct_indices`: `[0]` or `[1]`.\n",
    "   - `matching`: 3-5 unique `matching_pairs` `{left,right}`.\n",
    "   - `short_answer` (optional, <=20% of items): concise fill-in-the-blank (`________`) or short term/command recall; `accepted_answers`: 1-4 concise exact/synonym strings.\n",
    "5. Provide a concise `rationale` (1-2 short sentences). Do not invent facts. Output ONLY valid JSON matching the schema."
);

const STUDY_MATERIAL_MIXED_FLASHCARDS_ONLY_PROMPT: &str = concat!(
    "You are GabayAI. Analyze the source concepts, Priority Keywords, tables, diagrams, and tested rules to produce ONLY thorough active-recall `flashcards` strictly from the source.\n",
    "Rules:\n",
    "1. Honor the Coverage Target and cover EVERY distinct concept, Priority Keyword, definition, contrast, process stage, and cause-effect relationship without padding; distill tested concepts cleanly without copying MCQ option lists or leading numbers.\n",
    "2. Skip boundary-cut fragments and bare answer-key tables; never cite bare question numbers.\n",
    "3. Keep `front` and `back` concise; add `hint` or `explanation` only when genuinely helpful.\n",
    "4. Do not invent facts. Output ONLY valid JSON matching the schema."
);

pub fn study_material_system_prompt(mode: GenerationMode) -> &'static str {
    study_material_system_prompt_for(mode, SourceProfile::Mixed)
}

pub fn study_material_system_prompt_for(mode: GenerationMode, profile: SourceProfile) -> &'static str {
    match (profile, mode) {
        (SourceProfile::LectureDocument, GenerationMode::Both) => STUDY_MATERIAL_LECTURE_BOTH_PROMPT,
        (SourceProfile::LectureDocument, GenerationMode::QuizOnly) => STUDY_MATERIAL_LECTURE_QUIZ_ONLY_PROMPT,
        (SourceProfile::LectureDocument, GenerationMode::FlashcardsOnly) => {
            STUDY_MATERIAL_LECTURE_FLASHCARDS_ONLY_PROMPT
        }
        (SourceProfile::QuizBank, GenerationMode::Both) => STUDY_MATERIAL_QUIZ_BANK_BOTH_PROMPT,
        (SourceProfile::QuizBank, GenerationMode::QuizOnly) => STUDY_MATERIAL_QUIZ_BANK_QUIZ_ONLY_PROMPT,
        (SourceProfile::QuizBank, GenerationMode::FlashcardsOnly) => STUDY_MATERIAL_QUIZ_BANK_FLASHCARDS_ONLY_PROMPT,
        (SourceProfile::Mixed, GenerationMode::Both) => STUDY_MATERIAL_MIXED_BOTH_PROMPT,
        (SourceProfile::Mixed, GenerationMode::QuizOnly) => STUDY_MATERIAL_MIXED_QUIZ_ONLY_PROMPT,
        (SourceProfile::Mixed, GenerationMode::FlashcardsOnly) => STUDY_MATERIAL_MIXED_FLASHCARDS_ONLY_PROMPT,
    }
}

pub const EXPLANATION_SYSTEM_PROMPT: &str =
    "GabayAI tutor. Return ONLY valid JSON matching the schema. Be ultra-concise, accurate, and direct with no filler.";

pub const QUIZ_SUMMARY_SYSTEM_PROMPT: &str = concat!(
    "GabayAI study coach. Return ONLY valid JSON matching the schema. ",
    "Analyze the student's quiz results by grouping concepts and topics rather than repeating every question verbatim. ",
    "Be encouraging, specific, concise, and actionable with no filler."
);

pub const QUIZ_FOLLOWUP_SYSTEM_PROMPT: &str = concat!(
    "You are GabayAI, a patient and concise study tutor. Answer the student's follow-up question clearly using clean Markdown ",
    "(and LaTeX math with `$...$` when helpful). Keep answers focused, accurate, and grounded in the quiz question context without filler."
);

pub const FLASHCARD_TUTOR_SYSTEM_PROMPT: &str = concat!(
    "You are GabayAI, a patient and concise active-recall study tutor. Help the student understand this flashcard using clean Markdown ",
    "(examples, analogies, contrasts, or mnemonics when helpful). Keep replies clear, accurate, and concise."
);

pub const SHORT_ANSWER_GRADING_SYSTEM_PROMPT: &str = concat!(
    "You are GabayAI strict-but-fair answer grader. Return ONLY valid JSON matching the schema. ",
    "Accept equivalent phrasing, standard abbreviations, or minor spelling variants that demonstrate the exact same concept as the accepted answers; ",
    "reject vague, wrong, or opposite answers."
);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct GenerationOptions {
    #[serde(default)]
    pub difficulty: GenerationDifficulty,
    #[serde(default)]
    pub density: GenerationDensity,
    #[serde(default = "default_output_language")]
    pub output_language: String,
    #[serde(default)]
    pub custom_instructions: Option<String>,
}

fn default_output_language() -> String {
    "English".to_owned()
}

impl Default for GenerationOptions {
    fn default() -> Self {
        Self {
            difficulty: GenerationDifficulty::Standard,
            density: GenerationDensity::Normal,
            output_language: default_output_language(),
            custom_instructions: None,
        }
    }
}

impl GenerationOptions {
    pub fn from_deck(deck: &Deck) -> Self {
        Self {
            difficulty: deck.difficulty,
            density: deck.density,
            output_language: if deck.output_language.trim().is_empty() {
                default_output_language()
            } else {
                deck.output_language.trim().to_owned()
            },
            custom_instructions: clean_optional_text(deck.custom_instructions.clone()),
        }
    }

    pub fn normalized_language(&self) -> &str {
        let trimmed = self.output_language.trim();
        if trimmed.is_empty() { "English" } else { trimmed }
    }

    pub fn normalized_instructions(&self) -> Option<&str> {
        self.custom_instructions
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    pub fn is_default(&self) -> bool {
        self.difficulty == GenerationDifficulty::Standard
            && self.density == GenerationDensity::Normal
            && self.normalized_language().eq_ignore_ascii_case("English")
            && self.normalized_instructions().is_none()
    }

    pub fn prompt_block(&self) -> String {
        if self.is_default() {
            return String::new();
        }

        let mut lines: Vec<String> = Vec::new();
        match self.difficulty {
            GenerationDifficulty::Intro => lines.push(
                "- Difficulty: Introductory — focus on foundational terminology, clear intuitions, and approachable examples."
                    .to_owned(),
            ),
            GenerationDifficulty::Standard => lines.push(
                "- Difficulty: Standard — balance core concept recall with applied scenarios.".to_owned(),
            ),
            GenerationDifficulty::ExamHard => lines.push(
                "- Difficulty: Exam-Hard — emphasize multi-step reasoning, subtle edge cases, troubleshooting, and close distractors."
                    .to_owned(),
            ),
        }

        match self.density {
            GenerationDensity::Light => lines.push(
                "- Density: Light — extract only the highest-yield key takeaways and core concepts; keep item count compact."
                    .to_owned(),
            ),
            GenerationDensity::Normal => {}
            GenerationDensity::Thorough => lines.push(
                "- Density: Thorough — cover every detail, distinction, exception, and sub-step comprehensively."
                    .to_owned(),
            ),
        }

        let lang = self.normalized_language();
        if !lang.eq_ignore_ascii_case("English") {
            if lang.eq_ignore_ascii_case("Taglish") {
                lines.push(
                    "- Output Language: Taglish (natural Filipino-English mix used in Philippine classrooms; keep technical terms in English). Write stems, options, flashcards, and rationales in Taglish."
                        .to_owned(),
                );
            } else {
                lines.push(format!(
                    "- Output Language: {lang}. Write all flashcard fronts/backs/hints/explanations, quiz questions, options, accepted answers, and rationales in {lang} (keep unavoidable proper nouns/code identifiers intact)."
                ));
            }
        }

        if let Some(instructions) = self.normalized_instructions() {
            lines.push(format!("- Custom Focus Instructions: {instructions}"));
        }

        if lines.is_empty() {
            String::new()
        } else {
            format!("Generation Preferences:\n{}\n\n", lines.join("\n"))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TutorRole {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TutorMessage {
    pub role: TutorRole,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ShortAnswerGradeResult {
    pub is_correct: bool,
    #[serde(default)]
    pub feedback: String,
}

pub fn format_source_citation(page_range: Option<(u32, u32)>, is_slide_deck: bool) -> Option<String> {
    let (start, end) = page_range?;
    if start == 0 || end == 0 {
        return None;
    }
    let (s, e) = if start <= end { (start, end) } else { (end, start) };
    Some(match (is_slide_deck, s == e) {
        (true, true) => format!("Slide {s}"),
        (true, false) => format!("Slides {s}–{e}"),
        (false, true) => format!("Page {s}"),
        (false, false) => format!("Pages {s}–{e}"),
    })
}

pub fn format_photo_citation(photo_start_index: usize, count: usize) -> String {
    let start = photo_start_index + 1;
    let end = photo_start_index + count.max(1);
    if start == end {
        format!("Photo {start}")
    } else {
        format!("Photos {start}–{end}")
    }
}

pub fn normalize_short_answer(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().to_lowercase().chars().collect();
    let mut cleaned = String::with_capacity(chars.len());
    let mut prev_space = true;

    for (i, &ch) in chars.iter().enumerate() {
        let keep_char = ch.is_alphanumeric()
            || matches!(ch, '+' | '#' | '/')
            || (ch == '.'
                && i > 0
                && i + 1 < chars.len()
                && chars[i - 1].is_ascii_digit()
                && chars[i + 1].is_ascii_digit());

        if keep_char {
            cleaned.push(ch);
            prev_space = false;
        } else if !prev_space {
            cleaned.push(' ');
            prev_space = true;
        }
    }

    let trimmed = cleaned.trim();
    for prefix in ["the ", "an ", "a "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let rest_trimmed = rest.trim();
            if !rest_trimmed.is_empty() {
                return rest_trimmed.to_owned();
            }
        }
    }

    trimmed.to_owned()
}

pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let m = a_chars.len();
    let n = b_chars.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }

    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr: Vec<usize> = vec![0; n + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[n]
}

pub fn matches_short_answer(submitted: &str, accepted_answers: &[String]) -> bool {
    let norm_sub = normalize_short_answer(submitted);
    if norm_sub.is_empty() {
        return false;
    }

    for accepted in accepted_answers {
        let norm_acc = normalize_short_answer(accepted);
        if norm_acc.is_empty() {
            continue;
        }
        if norm_sub == norm_acc {
            return true;
        }

        let acc_len = norm_acc.chars().count();
        let sub_len = norm_sub.chars().count();
        if acc_len < 4 || sub_len < 4 {
            continue;
        }

        let max_len = acc_len.max(sub_len);
        let dist = levenshtein_distance(&norm_sub, &norm_acc);
        if acc_len <= 7 {
            if dist <= 1 {
                return true;
            }
        } else if dist <= 2 && (dist as f64 / max_len as f64) <= 0.2 {
            return true;
        }
    }

    false
}

pub fn short_answer_grading_schema() -> Value {
    json!({
        "type": "object",
        "required": ["is_correct", "feedback"],
        "additionalProperties": false,
        "properties": {
            "is_correct": { "type": "boolean" },
            "feedback": { "type": "string" }
        }
    })
}

pub fn short_answer_grading_user_prompt(question: &QuizQuestion, submitted_answer: &str) -> String {
    let accepted = if question.accepted_answers.0.is_empty() {
        "None listed".to_owned()
    } else {
        question.accepted_answers.0.join("; ")
    };

    format!(
        "Question: {}\nAccepted Answers: {}\nRationale: {}\nStudent Answer: {}\n\n\
         Does the student's answer demonstrate the exact required concept or an equivalent answer? \
         Return JSON {{\"is_correct\": boolean, \"feedback\": \"<=25 words concise feedback\"}}.",
        question.question.trim(),
        accepted,
        question.rationale.trim(),
        submitted_answer.trim()
    )
}

pub fn quiz_followup_messages(
    question: &QuizQuestion,
    answer: Option<&SubmittedQuizAnswer>,
    initial_explanation: Option<&str>,
    history: &[TutorMessage],
    user_message: &str,
) -> Vec<TutorMessage> {
    let correct_summary = quiz_question_correct_answer_text(question);
    let student_summary = answer
        .map(|ans| QuizPerformanceItem::from_question_and_answer(question, ans).user_answer)
        .unwrap_or_else(|| "Not answered yet".to_owned());
    let mut context_block = format!(
        "Quiz Question Context:\n- Type: {}\n- Question: {}\n- Student Answer: {}\n- Correct Answer: {}\n- Rationale: {}",
        question.question_type.label(),
        question.question.trim(),
        student_summary,
        correct_summary,
        question.rationale.trim()
    );
    if !question.options.0.is_empty() {
        let _ = write!(context_block, "\n- Options: {}", question.options.0.join(" | "));
    }
    if let Some(citation) = question
        .source_citation
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let _ = write!(context_block, "\n- Source: {citation}");
    }

    let mut messages = Vec::with_capacity(2 + history.len() + 1);
    messages.push(TutorMessage {
        role: TutorRole::User,
        content: context_block,
    });
    if let Some(expl) = initial_explanation.map(str::trim).filter(|s| !s.is_empty()) {
        messages.push(TutorMessage {
            role: TutorRole::Assistant,
            content: expl.to_owned(),
        });
    }
    for turn in history {
        let trimmed = turn.content.trim();
        if !trimmed.is_empty() {
            messages.push(TutorMessage {
                role: turn.role,
                content: trimmed.to_owned(),
            });
        }
    }
    messages.push(TutorMessage {
        role: TutorRole::User,
        content: user_message.trim().to_owned(),
    });
    messages
}

pub fn flashcard_tutor_messages(
    card: &crate::models::Flashcard,
    deck_title: &str,
    history: &[TutorMessage],
    user_message: &str,
) -> Vec<TutorMessage> {
    let mut context_block = format!(
        "Flashcard Context (Deck: {}):\n- Front: {}\n- Back: {}",
        deck_title.trim(),
        card.front.trim(),
        card.back.trim()
    );
    if let Some(hint) = card.hint.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(context_block, "\n- Hint: {hint}");
    }
    if let Some(expl) = card.explanation.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(context_block, "\n- Explanation: {expl}");
    }
    if let Some(citation) = card.source_citation.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(context_block, "\n- Source: {citation}");
    }

    let mut messages = Vec::with_capacity(1 + history.len() + 1);
    messages.push(TutorMessage {
        role: TutorRole::User,
        content: context_block,
    });
    for turn in history {
        let trimmed = turn.content.trim();
        if !trimmed.is_empty() {
            messages.push(TutorMessage {
                role: turn.role,
                content: trimmed.to_owned(),
            });
        }
    }
    messages.push(TutorMessage {
        role: TutorRole::User,
        content: user_message.trim().to_owned(),
    });
    messages
}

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
    #[serde(default, alias = "answers")]
    pub accepted_answers: Vec<String>,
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

    pub fn add(&mut self, other: TokenUsage) {
        self.prompt_tokens = self.prompt_tokens.saturating_add(other.prompt_tokens.max(0));
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens.max(0));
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
    hasher.update(b"gabay:text:v4\0");
    hasher.update(chunk_text.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn text_chunk_cache_hash_with_context(chunk_text: &str, context: &ChunkAnalysisContext) -> String {
    text_chunk_cache_hash_with_options(chunk_text, context, None)
}

pub fn text_chunk_cache_hash_with_options(
    chunk_text: &str,
    context: &ChunkAnalysisContext,
    pdf_visual_scope: Option<(&str, u32, u32)>,
) -> String {
    text_chunk_cache_hash_with_generation_options(chunk_text, context, pdf_visual_scope, &GenerationOptions::default())
}

pub fn text_chunk_cache_hash_with_generation_options(
    chunk_text: &str,
    context: &ChunkAnalysisContext,
    pdf_visual_scope: Option<(&str, u32, u32)>,
    options: &GenerationOptions,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"gabay:text:v5\0");
    hasher.update(chunk_text.trim().as_bytes());
    hasher.update(b"\0");
    hasher.update(context.effective_profile().as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(context.active_section.as_deref().unwrap_or("").trim().as_bytes());
    hasher.update(b"\0");
    for kw in &context.priority_keywords {
        hasher.update(kw.as_bytes());
        hasher.update(b"\0");
    }
    if let Some((pdf_sha256, page_start, page_end)) = pdf_visual_scope {
        hasher.update(b"pdf-visual\0");
        hasher.update(pdf_sha256.as_bytes());
        hasher.update(b"\0");
        hasher.update(page_start.to_le_bytes());
        hasher.update(page_end.to_le_bytes());
    }
    hash_generation_options(&mut hasher, options);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn photo_batch_cache_hash(images: &[ImageInput]) -> String {
    photo_batch_cache_hash_with_options(images, &GenerationOptions::default())
}

pub fn photo_batch_cache_hash_with_options(images: &[ImageInput], options: &GenerationOptions) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"gabay:photos:v4\0");
    for image in images {
        hasher.update(image.mime_type.as_bytes());
        hasher.update(b"\0");
        hasher.update((image.bytes.len() as u64).to_le_bytes());
        hasher.update(&image.bytes);
        hasher.update(b"\0");
    }
    hash_generation_options(&mut hasher, options);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn hash_generation_options(hasher: &mut Sha256, options: &GenerationOptions) {
    hasher.update(b"opts\0");
    hasher.update(options.difficulty.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(options.density.as_str().as_bytes());
    hasher.update(b"\0");
    hasher.update(options.normalized_language().to_lowercase().as_bytes());
    hasher.update(b"\0");
    hasher.update(options.normalized_instructions().unwrap_or("").as_bytes());
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmittedQuizAnswer {
    Single(usize),
    Multiple(Vec<usize>),
    Matching(Vec<usize>),
    ShortAnswer { text: String, ai_correct: Option<bool> },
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
            Self::ShortAnswer { text, ai_correct } => {
                let norm = normalize_short_answer(text);
                let flag = match ai_correct {
                    Some(true) => "1",
                    Some(false) => "0",
                    None => "u",
                };
                format!("short:{flag}:{norm}")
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
            (QuizQuestionType::ShortAnswer, Self::ShortAnswer { text, ai_correct }) => {
                ai_correct.unwrap_or_else(|| matches_short_answer(text, &question.accepted_answers.0))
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
    let context = analyze_chunk_standalone(chunk_text);
    study_material_user_prompt_with_context(chunk_text, chunk_index, total_chunks, mode, &context)
}

pub fn study_material_user_prompt_with_context(
    chunk_text: &str,
    chunk_index: usize,
    total_chunks: usize,
    mode: GenerationMode,
    context: &ChunkAnalysisContext,
) -> String {
    study_material_user_prompt_with_options(
        chunk_text,
        chunk_index,
        total_chunks,
        mode,
        context,
        &GenerationOptions::default(),
    )
}

pub fn study_material_user_prompt_with_options(
    chunk_text: &str,
    chunk_index: usize,
    total_chunks: usize,
    mode: GenerationMode,
    context: &ChunkAnalysisContext,
    options: &GenerationOptions,
) -> String {
    let boundary_note = if total_chunks > 1 {
        " Extract every complete item in this excerpt and skip any cut-off fragment at the start or end boundary."
    } else {
        ""
    };
    let task_line = match (context.effective_profile(), mode) {
        (SourceProfile::LectureDocument, GenerationMode::Both) => {
            "Analyze the Priority Keywords and relationships above, then generate active-recall flashcards and situational/applied quiz questions (with plausible distractors and no shuffle-breaking options) from this lecture excerpt."
        }
        (SourceProfile::LectureDocument, GenerationMode::QuizOnly) => {
            "Analyze the Priority Keywords and relationships above, then generate situational/applied quiz questions only (with plausible distractors and no shuffle-breaking options) from this lecture excerpt."
        }
        (SourceProfile::LectureDocument, GenerationMode::FlashcardsOnly) => {
            "Analyze the Priority Keywords and relationships above, then generate active-recall flashcards only from this lecture excerpt."
        }
        (SourceProfile::QuizBank, GenerationMode::Both) => {
            "Extract ONLY the explicit quiz questions written in this excerpt 1:1 without inventing, duplicating, or adding extra questions, and distill standalone active-recall flashcards for the underlying concepts tested."
        }
        (SourceProfile::QuizBank, GenerationMode::QuizOnly) => {
            "Extract ONLY the explicit quiz questions written in this excerpt 1:1 without inventing, duplicating, or adding any extra questions."
        }
        (SourceProfile::QuizBank, GenerationMode::FlashcardsOnly) => {
            "Distill standalone active-recall flashcards only for the concepts tested in this excerpt."
        }
        (SourceProfile::Mixed, GenerationMode::Both) => {
            "Extract explicit quiz questions cleanly and analyze the lecture concepts and Priority Keywords to generate active-recall flashcards and situational/applied quiz questions from this excerpt."
        }
        (SourceProfile::Mixed, GenerationMode::QuizOnly) => {
            "Extract explicit quiz questions cleanly and analyze the lecture concepts and Priority Keywords to generate situational/applied quiz questions only from this excerpt."
        }
        (SourceProfile::Mixed, GenerationMode::FlashcardsOnly) => {
            "Generate active-recall flashcards only covering the concepts and Priority Keywords in this excerpt."
        }
    };
    let brief = context.prompt_brief_for_mode_with_density(chunk_text, mode, None, options.density);
    let opts_block = options.prompt_block();

    format!(
        "Study Material (Part {} of {}):\n\n{}{}\n---\n{}\n---\n\n{}{}",
        chunk_index + 1,
        total_chunks,
        opts_block,
        brief.trim_end(),
        chunk_text,
        task_line,
        boundary_note
    )
}

#[allow(clippy::too_many_arguments)]
pub fn study_material_pdf_chunk_user_prompt(
    chunk_text: &str,
    chunk_index: usize,
    total_chunks: usize,
    mode: GenerationMode,
    context: &ChunkAnalysisContext,
    page_start: u32,
    page_end: u32,
) -> String {
    study_material_pdf_chunk_user_prompt_with_options(
        chunk_text,
        chunk_index,
        total_chunks,
        mode,
        context,
        page_start,
        page_end,
        &GenerationOptions::default(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn study_material_pdf_chunk_user_prompt_with_options(
    chunk_text: &str,
    chunk_index: usize,
    total_chunks: usize,
    mode: GenerationMode,
    context: &ChunkAnalysisContext,
    page_start: u32,
    page_end: u32,
    options: &GenerationOptions,
) -> String {
    let visual_pages = usize::try_from(page_end.saturating_sub(page_start) + 1).unwrap_or(1);
    let brief = context.prompt_brief_for_mode_with_density(chunk_text, mode, Some(visual_pages), options.density);
    let opts_block = options.prompt_block();
    let task_line = match mode {
        GenerationMode::Both => {
            "Read both the extracted text and the attached PDF pages in scope, then generate comprehensive active-recall flashcards and varied situational/applied quiz questions covering all concepts, tables, diagrams, and code shown on those pages."
        }
        GenerationMode::QuizOnly => {
            "Read both the extracted text and the attached PDF pages in scope, then generate comprehensive situational/applied quiz questions only covering all concepts, tables, diagrams, and code shown on those pages."
        }
        GenerationMode::FlashcardsOnly => {
            "Read both the extracted text and the attached PDF pages in scope, then generate comprehensive active-recall flashcards only covering all concepts, tables, diagrams, and code shown on those pages."
        }
    };

    format!(
        "Study Material (Part {} of {}, Pages {}-{}):\n\n{}{}\n\
         Attached PDF Scope: Read Pages {}-{} of the attached PDF carefully, including every diagram, comparison table, flowchart, chart, and image-only slide that text extraction missed. Focus STRICTLY on Pages {}-{} — do not create items from pages outside {}-{}.\n\n\
         ---\n{}\n---\n\n{}",
        chunk_index + 1,
        total_chunks,
        page_start,
        page_end,
        opts_block,
        brief.trim_end(),
        page_start,
        page_end,
        page_start,
        page_end,
        page_start,
        page_end,
        chunk_text,
        task_line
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
    study_material_photo_user_prompt_with_options(
        photo_start_index,
        photo_count_in_batch,
        total_photos,
        batch_index,
        total_batches,
        mode,
        &GenerationOptions::default(),
    )
}

pub fn study_material_photo_user_prompt_with_options(
    photo_start_index: usize,
    photo_count_in_batch: usize,
    total_photos: usize,
    batch_index: usize,
    total_batches: usize,
    mode: GenerationMode,
    options: &GenerationOptions,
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
    let coverage_note = match options.density {
        GenerationDensity::Light => format!(
            " Focus on the highest-yield terms and concepts across {} (about 2-3 concise items per photo).",
            if photo_count_in_batch <= 1 {
                "this photo"
            } else {
                "all attached photos"
            }
        ),
        GenerationDensity::Normal => format!(
            " Cover EVERY distinct term, diagram/table detail, equation, and rule across {} (typically ~4-6 items per content-rich slide/note photo, or every complete explicit exam question visible — never stop at a 2-3 item sample).",
            if photo_count_in_batch <= 1 {
                "this photo"
            } else {
                "all attached photos"
            }
        ),
        GenerationDensity::Thorough => format!(
            " Extract thoroughly across {} covering every term, diagram/table cell, contrast, equation, and rule (~6-9 items per content-rich slide/note photo).",
            if photo_count_in_batch <= 1 {
                "this photo"
            } else {
                "all attached photos"
            }
        ),
    };
    let task_line = match mode {
        GenerationMode::Both => {
            "If the photos show explicit exam questions, extract them cleanly; if they show lecture slides, notes, tables, or diagrams, analyze the key terms and relationships to generate active-recall flashcards and situational/applied quiz questions (with plausible distractors and no 'All/None of the above' options)."
        }
        GenerationMode::FlashcardsOnly => {
            "Analyze all key terms, definitions, equations, and relationships visible in the attached photo(s) and generate active-recall flashcards only."
        }
        GenerationMode::QuizOnly => {
            "If the photos show explicit exam questions, extract them cleanly; if they show lecture slides, notes, tables, or diagrams, analyze the key terms and relationships to generate situational/applied quiz questions only (with plausible distractors and no 'All/None of the above' options)."
        }
    };
    let opts_block = options.prompt_block();

    format!(
        "Study Material ({range_label}{batch_note}):\n\n{opts_block}\
         Carefully read all printed text, handwritten notes, equations, tables, charts, diagrams, \
         and explicit questions visible across the attached photo(s) in order. \
         Base every item strictly on what is shown in the photo(s) without inventing facts.\n\n\
         {task_line}{coverage_note}{boundary_note}"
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
        (QuizQuestionType::ShortAnswer, SubmittedQuizAnswer::ShortAnswer { text, .. }) => {
            let expected = question.accepted_answers.0.join("; ");
            let submitted = if text.trim().is_empty() {
                "Blank".to_owned()
            } else {
                text.trim().to_owned()
            };

            if answer.is_correct_for(question) {
                format!(
                    "Short-Answer Question: {}\nStudent answered: {submitted}\nAccepted answers: {expected}\nRationale: {}\nReturn JSON {{\"why_correct\":\"<=25 words\"}}.",
                    question.question, question.rationale
                )
            } else {
                format!(
                    "Short-Answer Question: {}\nStudent answered: {submitted}\nAccepted answers: {expected}\nRationale: {}\nReturn JSON {{\"why_wrong\":\"<=30 words\",\"why_correct\":\"<=25 words\"}}.",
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuizPerformanceItem {
    pub question: String,
    pub question_type: QuizQuestionType,
    pub is_correct: bool,
    pub user_answer: String,
    pub correct_answer: String,
    pub rationale: String,
}

impl QuizPerformanceItem {
    pub fn from_question_and_answer(question: &QuizQuestion, answer: &SubmittedQuizAnswer) -> Self {
        let is_correct = answer.is_correct_for(question);

        let (user_answer, correct_answer) = match (question.question_type, answer) {
            (QuizQuestionType::Matching, SubmittedQuizAnswer::Matching(selected_matches)) => {
                let pairs = &question.matching_pairs.0;
                let correct = pairs
                    .iter()
                    .map(|pair| format!("{} -> {}", pair.left, pair.right))
                    .collect::<Vec<_>>()
                    .join("; ");

                let user = if is_correct {
                    "All pairs matched correctly".to_owned()
                } else {
                    let mismatches = pairs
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
                            Some(format!("{} -> {} (expected: {})", pair.left, chosen_text, pair.right))
                        })
                        .collect::<Vec<_>>();
                    if mismatches.is_empty() {
                        "Submitted".to_owned()
                    } else {
                        mismatches.join("; ")
                    }
                };

                (user, correct)
            }
            (QuizQuestionType::MultipleSelect, SubmittedQuizAnswer::Multiple(selected_indices)) => {
                let options = &question.options.0;
                let mut sorted_selected = selected_indices.clone();
                sorted_selected.sort_unstable();
                sorted_selected.dedup();
                let correct_indices = question.resolved_correct_indices();

                (
                    join_option_labels(options, &sorted_selected),
                    join_option_labels(options, &correct_indices),
                )
            }
            (QuizQuestionType::ShortAnswer, SubmittedQuizAnswer::ShortAnswer { text, .. }) => {
                let user = if text.trim().is_empty() {
                    "Unanswered".to_owned()
                } else {
                    text.trim().to_owned()
                };
                let correct = question.accepted_answers.0.join(" / ");
                (user, correct)
            }
            (_, SubmittedQuizAnswer::Single(selected_index)) => {
                let options = &question.options.0;
                let correct_indices = question.resolved_correct_indices();
                let user = options
                    .get(*selected_index)
                    .map(String::as_str)
                    .unwrap_or("Unknown option")
                    .to_owned();
                let correct = join_option_labels(options, &correct_indices);

                (user, correct)
            }
            _ => {
                let options = &question.options.0;
                let correct = if question.question_type == QuizQuestionType::Matching {
                    question
                        .matching_pairs
                        .0
                        .iter()
                        .map(|pair| format!("{} -> {}", pair.left, pair.right))
                        .collect::<Vec<_>>()
                        .join("; ")
                } else if question.question_type == QuizQuestionType::ShortAnswer {
                    question.accepted_answers.0.join(" / ")
                } else {
                    join_option_labels(options, &question.resolved_correct_indices())
                };
                ("Unanswered".to_owned(), correct)
            }
        };

        Self {
            question: question.question.trim().to_owned(),
            question_type: question.question_type,
            is_correct,
            user_answer,
            correct_answer,
            rationale: question.rationale.trim().to_owned(),
        }
    }
}

pub fn quiz_summary_max_output_tokens(has_correct: bool, has_wrong: bool) -> u32 {
    if has_correct && has_wrong { 550 } else { 420 }
}

pub fn quiz_summary_schema(has_correct: bool, has_wrong: bool) -> Value {
    let mut required = Vec::new();
    let mut properties = serde_json::Map::new();

    if has_correct {
        required.push("strengths");
        properties.insert(
            "strengths".to_owned(),
            json!({
                "type": "array",
                "maxItems": 5,
                "items": { "type": "string" }
            }),
        );
    }

    if has_wrong {
        required.push("weaknesses");
        properties.insert(
            "weaknesses".to_owned(),
            json!({
                "type": "array",
                "maxItems": 5,
                "items": { "type": "string" }
            }),
        );
    }

    required.push("focus_areas");
    properties.insert(
        "focus_areas".to_owned(),
        json!({
            "type": "array",
            "maxItems": 5,
            "items": { "type": "string" }
        }),
    );

    json!({
        "type": "object",
        "required": required,
        "additionalProperties": false,
        "properties": properties
    })
}

pub fn quiz_summary_user_prompt(deck_title: &str, items: &[QuizPerformanceItem]) -> String {
    const MAX_LISTED_PER_GROUP: usize = 25;

    let total = items.len();
    let correct_items: Vec<&QuizPerformanceItem> = items.iter().filter(|item| item.is_correct).collect();
    let wrong_items: Vec<&QuizPerformanceItem> = items.iter().filter(|item| !item.is_correct).collect();
    let correct_count = correct_items.len();
    let score_percent = ((correct_count as f64 / total.max(1) as f64) * 100.0).round() as i32;

    let mut out = format!(
        "Deck: {}\nScore: {correct_count}/{total} ({score_percent}%)\n",
        truncate_chars(deck_title.trim(), 120)
    );

    if !wrong_items.is_empty() {
        out.push_str("\nMissed Questions:\n");
        for item in wrong_items.iter().take(MAX_LISTED_PER_GROUP) {
            let _ = write!(
                out,
                "- [{}] {} | Student: {} | Correct: {}",
                item.question_type.label(),
                truncate_chars(&item.question, 160),
                truncate_chars(&item.user_answer, 120),
                truncate_chars(&item.correct_answer, 120),
            );
            if !item.rationale.is_empty() {
                let _ = write!(out, " | Note: {}", truncate_chars(&item.rationale, 120));
            }
            out.push('\n');
        }
        if wrong_items.len() > MAX_LISTED_PER_GROUP {
            let _ = writeln!(
                out,
                "(+{} more missed questions)",
                wrong_items.len() - MAX_LISTED_PER_GROUP
            );
        }
    }

    if !correct_items.is_empty() {
        out.push_str("\nAnswered Correctly:\n");
        for item in correct_items.iter().take(MAX_LISTED_PER_GROUP) {
            let _ = writeln!(
                out,
                "- [{}] {} -> {}",
                item.question_type.label(),
                truncate_chars(&item.question, 120),
                truncate_chars(&item.correct_answer, 100),
            );
        }
        if correct_items.len() > MAX_LISTED_PER_GROUP {
            let _ = writeln!(
                out,
                "(+{} more correct questions)",
                correct_items.len() - MAX_LISTED_PER_GROUP
            );
        }
    }

    let has_correct = !correct_items.is_empty();
    let has_wrong = !wrong_items.is_empty();

    match (has_correct, has_wrong) {
        (true, true) => out.push_str(
            "\nReturn JSON with 2-4 concise bullets in `strengths` (concepts mastered), 2-4 concise bullets in `weaknesses` (specific knowledge gaps or misconceptions), and 2-3 actionable study priorities in `focus_areas`.",
        ),
        (true, false) => out.push_str(
            "\nPerfect score! Return JSON with 2-4 concise bullets in `strengths` (concepts mastered) and 1-2 retention or next-step tips in `focus_areas`.",
        ),
        (false, true) => out.push_str(
            "\nReturn JSON with 2-4 concise bullets in `weaknesses` (core knowledge gaps or misconceptions) and 2-3 foundational study priorities in `focus_areas`.",
        ),
        (false, false) => out.push_str("\nReturn JSON with `focus_areas`."),
    }

    out
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    let mut chars = trimmed.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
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

struct JsonStringDecoder {
    phase: StringDecodePhase,
    high_surrogate: Option<u16>,
}

impl JsonStringDecoder {
    fn new() -> Self {
        Self {
            phase: StringDecodePhase::Normal,
            high_surrogate: None,
        }
    }

    fn reset(&mut self) {
        self.phase = StringDecodePhase::Normal;
        self.high_surrogate = None;
    }

    fn clear_surrogate(&mut self) {
        self.high_surrogate = None;
    }

    fn decode(&mut self, ch: char) -> StringCharAction {
        match self.phase {
            StringDecodePhase::Normal => match ch {
                '"' => {
                    if let Some(high) = self.high_surrogate.take() {
                        let _ = high;
                    }
                    StringCharAction::EndString
                }
                '\\' => {
                    self.phase = StringDecodePhase::Escape;
                    StringCharAction::NeedMore
                }
                other => {
                    self.high_surrogate = None;
                    StringCharAction::Emit(other)
                }
            },
            StringDecodePhase::Escape => {
                self.phase = StringDecodePhase::Normal;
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
                        self.phase = StringDecodePhase::Unicode { digits: [0; 4], len: 0 };
                        StringCharAction::NeedMore
                    }
                    other => StringCharAction::Emit(other),
                }
            }
            StringDecodePhase::Unicode { mut digits, mut len } => {
                if !ch.is_ascii_hexdigit() {
                    self.phase = StringDecodePhase::Normal;
                    self.high_surrogate = None;
                    return StringCharAction::Emit(ch);
                }

                digits[len] = ch as u8;
                len += 1;
                if len < 4 {
                    self.phase = StringDecodePhase::Unicode { digits, len };
                    return StringCharAction::NeedMore;
                }

                self.phase = StringDecodePhase::Normal;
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

pub struct ExplanationStreamFormatter {
    question_type: QuizQuestionType,
    is_correct: bool,
    mode: FormatterMode,
    leading_ws: String,
    json_state: JsonParseState,
    decoder: JsonStringDecoder,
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
            decoder: JsonStringDecoder::new(),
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
                self.decoder.clear_surrogate();
                String::new()
            }
        }
    }

    fn step_json(&mut self, ch: char, out: &mut String) {
        match self.json_state {
            JsonParseState::ExpectKeyOrEnd => {
                if ch == '"' {
                    self.current_key.clear();
                    self.decoder.reset();
                    self.json_state = JsonParseState::InKey;
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                }
            }
            JsonParseState::InKey => match self.decoder.decode(ch) {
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
                    self.decoder.reset();
                    self.json_state = JsonParseState::InValue;
                } else if ch == '{' || ch == '[' {
                    self.json_state = JsonParseState::SkippingNested {
                        depth: 1,
                        in_string: false,
                    };
                    self.decoder.reset();
                } else if ch == '}' {
                    self.json_state = JsonParseState::Done;
                } else {
                    self.json_state = JsonParseState::SkippingLiteral;
                }
            }
            JsonParseState::InValue => match self.decoder.decode(ch) {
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
                    if matches!(self.decoder.decode(ch), StringCharAction::EndString) {
                        in_string = false;
                    }
                    self.json_state = JsonParseState::SkippingNested { depth, in_string };
                } else {
                    match ch {
                        '"' => {
                            in_string = true;
                            self.decoder.reset();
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SummaryJsonState {
    ExpectKeyOrEnd,
    InKey,
    ExpectColon,
    ExpectValue,
    InArrayExpectItemOrEnd,
    InArrayItem,
    InSingleString,
    SkippingString {
        return_to_array: bool,
    },
    SkippingLiteral {
        return_to_array: bool,
    },
    SkippingNested {
        depth: usize,
        in_string: bool,
        return_to_array: bool,
    },
    Done,
}

pub struct QuizSummaryStreamFormatter {
    has_wrong: bool,
    mode: FormatterMode,
    leading_ws: String,
    json_state: SummaryJsonState,
    decoder: JsonStringDecoder,
    current_key: String,
    active_section: Option<&'static str>,
    wrote_section_heading: bool,
    emitted_any_section: bool,
    emitted_any_item_in_section: bool,
    item_started: bool,
    pending_bullet_ws: String,
}

impl QuizSummaryStreamFormatter {
    pub fn new(has_wrong: bool) -> Self {
        Self {
            has_wrong,
            mode: FormatterMode::Detecting,
            leading_ws: String::new(),
            json_state: SummaryJsonState::ExpectKeyOrEnd,
            decoder: JsonStringDecoder::new(),
            current_key: String::new(),
            active_section: None,
            wrote_section_heading: false,
            emitted_any_section: false,
            emitted_any_item_in_section: false,
            item_started: false,
            pending_bullet_ws: String::new(),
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
                        self.json_state = SummaryJsonState::ExpectKeyOrEnd;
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
                self.decoder.clear_surrogate();
                self.pending_bullet_ws.clear();
                String::new()
            }
        }
    }

    fn step_json(&mut self, ch: char, out: &mut String) {
        match self.json_state {
            SummaryJsonState::ExpectKeyOrEnd => {
                if ch == '"' {
                    self.current_key.clear();
                    self.decoder.reset();
                    self.json_state = SummaryJsonState::InKey;
                } else if ch == '}' {
                    self.json_state = SummaryJsonState::Done;
                }
            }
            SummaryJsonState::InKey => match self.decoder.decode(ch) {
                StringCharAction::Emit(c) => self.current_key.push(c),
                StringCharAction::EndString => {
                    self.json_state = SummaryJsonState::ExpectColon;
                }
                StringCharAction::NeedMore => {}
            },
            SummaryJsonState::ExpectColon => {
                if ch == ':' {
                    self.json_state = SummaryJsonState::ExpectValue;
                } else if ch == '}' {
                    self.json_state = SummaryJsonState::Done;
                }
            }
            SummaryJsonState::ExpectValue => {
                if ch.is_whitespace() {
                    return;
                }

                let section = summary_section_heading(&self.current_key, self.has_wrong);
                if section.is_some() {
                    self.active_section = section;
                    self.wrote_section_heading = false;
                    self.emitted_any_item_in_section = false;
                    self.item_started = false;
                    self.pending_bullet_ws.clear();
                    self.decoder.reset();

                    if ch == '[' {
                        self.json_state = SummaryJsonState::InArrayExpectItemOrEnd;
                    } else if ch == '"' {
                        self.json_state = SummaryJsonState::InSingleString;
                    } else if ch == '{' {
                        self.active_section = None;
                        self.json_state = SummaryJsonState::SkippingNested {
                            depth: 1,
                            in_string: false,
                            return_to_array: false,
                        };
                    } else if ch == '}' {
                        self.active_section = None;
                        self.json_state = SummaryJsonState::Done;
                    } else {
                        self.active_section = None;
                        self.json_state = SummaryJsonState::SkippingLiteral { return_to_array: false };
                    }
                } else if ch == '"' {
                    self.decoder.reset();
                    self.json_state = SummaryJsonState::SkippingString { return_to_array: false };
                } else if ch == '{' || ch == '[' {
                    self.decoder.reset();
                    self.json_state = SummaryJsonState::SkippingNested {
                        depth: 1,
                        in_string: false,
                        return_to_array: false,
                    };
                } else if ch == '}' {
                    self.json_state = SummaryJsonState::Done;
                } else {
                    self.json_state = SummaryJsonState::SkippingLiteral { return_to_array: false };
                }
            }
            SummaryJsonState::InArrayExpectItemOrEnd => {
                if ch.is_whitespace() || ch == ',' {
                    return;
                }
                if ch == '"' {
                    self.item_started = false;
                    self.pending_bullet_ws.clear();
                    self.decoder.reset();
                    self.json_state = SummaryJsonState::InArrayItem;
                } else if ch == ']' {
                    self.active_section = None;
                    self.json_state = SummaryJsonState::ExpectKeyOrEnd;
                } else if ch == '{' || ch == '[' {
                    self.decoder.reset();
                    self.json_state = SummaryJsonState::SkippingNested {
                        depth: 1,
                        in_string: false,
                        return_to_array: true,
                    };
                } else {
                    self.json_state = SummaryJsonState::SkippingLiteral { return_to_array: true };
                }
            }
            SummaryJsonState::InArrayItem => match self.decoder.decode(ch) {
                StringCharAction::Emit(c) => self.push_bullet_char(c, out),
                StringCharAction::EndString => {
                    self.item_started = false;
                    self.pending_bullet_ws.clear();
                    self.json_state = SummaryJsonState::InArrayExpectItemOrEnd;
                }
                StringCharAction::NeedMore => {}
            },
            SummaryJsonState::InSingleString => match self.decoder.decode(ch) {
                StringCharAction::Emit(c) => self.push_bullet_char(c, out),
                StringCharAction::EndString => {
                    self.item_started = false;
                    self.pending_bullet_ws.clear();
                    self.active_section = None;
                    self.json_state = SummaryJsonState::ExpectKeyOrEnd;
                }
                StringCharAction::NeedMore => {}
            },
            SummaryJsonState::SkippingString { return_to_array } => match self.decoder.decode(ch) {
                StringCharAction::EndString => {
                    self.json_state = if return_to_array {
                        SummaryJsonState::InArrayExpectItemOrEnd
                    } else {
                        SummaryJsonState::ExpectKeyOrEnd
                    };
                }
                StringCharAction::Emit(_) | StringCharAction::NeedMore => {}
            },
            SummaryJsonState::SkippingLiteral { return_to_array } => {
                if return_to_array {
                    if ch == ',' {
                        self.json_state = SummaryJsonState::InArrayExpectItemOrEnd;
                    } else if ch == ']' {
                        self.active_section = None;
                        self.json_state = SummaryJsonState::ExpectKeyOrEnd;
                    }
                } else if ch == ',' {
                    self.json_state = SummaryJsonState::ExpectKeyOrEnd;
                } else if ch == '}' {
                    self.json_state = SummaryJsonState::Done;
                }
            }
            SummaryJsonState::SkippingNested {
                mut depth,
                mut in_string,
                return_to_array,
            } => {
                if in_string {
                    if matches!(self.decoder.decode(ch), StringCharAction::EndString) {
                        in_string = false;
                    }
                    self.json_state = SummaryJsonState::SkippingNested {
                        depth,
                        in_string,
                        return_to_array,
                    };
                } else {
                    match ch {
                        '"' => {
                            in_string = true;
                            self.decoder.reset();
                        }
                        '{' | '[' => depth += 1,
                        '}' | ']' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                self.json_state = if return_to_array {
                                    SummaryJsonState::InArrayExpectItemOrEnd
                                } else {
                                    SummaryJsonState::ExpectKeyOrEnd
                                };
                                return;
                            }
                        }
                        _ => {}
                    }
                    self.json_state = SummaryJsonState::SkippingNested {
                        depth,
                        in_string,
                        return_to_array,
                    };
                }
            }
            SummaryJsonState::Done => {}
        }
    }

    fn push_bullet_char(&mut self, ch: char, out: &mut String) {
        let Some(heading) = self.active_section else {
            return;
        };

        if ch == '\r' {
            return;
        }
        let normalized = if ch == '\n' { ' ' } else { ch };

        if !self.item_started {
            if normalized.is_whitespace() {
                return;
            }
            if !self.wrote_section_heading {
                if self.emitted_any_section {
                    out.push_str("\n\n");
                }
                out.push_str("### ");
                out.push_str(heading);
                out.push('\n');
                self.wrote_section_heading = true;
                self.emitted_any_section = true;
            }
            if self.emitted_any_item_in_section {
                out.push('\n');
            }
            out.push_str("- ");
            self.emitted_any_item_in_section = true;
            self.item_started = true;
            out.push(normalized);
            return;
        }

        if normalized.is_whitespace() {
            if self.pending_bullet_ws.is_empty() {
                self.pending_bullet_ws.push(' ');
            }
        } else {
            if !self.pending_bullet_ws.is_empty() {
                out.push_str(&self.pending_bullet_ws);
                self.pending_bullet_ws.clear();
            }
            out.push(normalized);
        }
    }
}

fn summary_section_heading(key: &str, has_wrong: bool) -> Option<&'static str> {
    match key {
        "strengths" => Some("What You Did Well"),
        "weaknesses" => Some("Areas to Improve"),
        "focus_areas" => Some(if has_wrong {
            "What to Focus On Next"
        } else {
            "Next Steps to Keep It Fresh"
        }),
        _ => None,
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
        (QuizQuestionType::ShortAnswer, false, "why_wrong") => Some("What was missed"),
        (QuizQuestionType::ShortAnswer, false, "why_correct") => Some("Expected answer"),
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
    validate_and_normalize_inner(material, mode, false)
}

pub fn validate_and_normalize_supplement(
    material: GeneratedChunkMaterial,
    mode: GenerationMode,
) -> Result<GeneratedChunkMaterial, String> {
    validate_and_normalize_inner(material, mode, true)
}

fn validate_and_normalize_inner(
    material: GeneratedChunkMaterial,
    mode: GenerationMode,
    allow_partial_both: bool,
) -> Result<GeneratedChunkMaterial, String> {
    let flashcards = if mode.includes_flashcards() {
        let mut accepted: Vec<GeneratedFlashcard> = Vec::with_capacity(material.flashcards.len());
        for card in material.flashcards {
            let front = strip_leading_question_number(card.front.trim()).trim().to_owned();
            let back = card.back.trim().to_owned();
            if front.is_empty() || back.is_empty() {
                continue;
            }
            if accepted
                .iter()
                .any(|existing| is_near_duplicate_flashcard(&front, &back, &existing.front, &existing.back))
            {
                continue;
            }
            accepted.push(GeneratedFlashcard {
                front,
                back,
                hint: clean_optional_text(card.hint),
                explanation: clean_optional_text(card.explanation),
            });
        }
        accepted
    } else {
        Vec::new()
    };

    let quiz_questions = if mode.includes_quiz() {
        let mut accepted: Vec<GeneratedQuizQuestion> = Vec::with_capacity(material.quiz_questions.len());
        let mut accepted_sigs: Vec<(QuizQuestionType, String, Vec<String>, String)> =
            Vec::with_capacity(material.quiz_questions.len());

        for q in material.quiz_questions {
            let Some(normalized) = normalize_quiz_question(q) else {
                continue;
            };
            let cand_answer = generated_question_correct_answer_text(&normalized);
            let cand_sig = QuizSignatureInput {
                question_type: normalized.question_type,
                question: &normalized.question,
                options: &normalized.options,
                correct_answer_text: cand_answer.clone(),
            };
            let is_dup = accepted_sigs.iter().any(|(q_type, q_text, q_opts, ans_text)| {
                let existing_sig = QuizSignatureInput {
                    question_type: *q_type,
                    question: q_text,
                    options: q_opts,
                    correct_answer_text: ans_text.clone(),
                };
                is_near_duplicate_quiz_question(&cand_sig, &existing_sig)
            });
            if is_dup {
                continue;
            }
            accepted_sigs.push((
                normalized.question_type,
                normalized.question.clone(),
                normalized.options.clone(),
                cand_answer,
            ));
            accepted.push(normalized);
        }
        accepted
    } else {
        Vec::new()
    };

    if allow_partial_both && mode == GenerationMode::Both {
        if flashcards.is_empty() && quiz_questions.is_empty() {
            return Err("Neither additional flashcards nor additional quiz questions were produced".to_owned());
        }
    } else {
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
    }

    Ok(GeneratedChunkMaterial {
        flashcards,
        quiz_questions,
    })
}

pub fn merge_chunk_materials(
    mut base: GeneratedChunkMaterial,
    supplement: GeneratedChunkMaterial,
    mode: GenerationMode,
) -> GeneratedChunkMaterial {
    if mode.includes_flashcards() {
        for card in supplement.flashcards {
            if !base
                .flashcards
                .iter()
                .any(|existing| is_near_duplicate_flashcard(&card.front, &card.back, &existing.front, &existing.back))
            {
                base.flashcards.push(card);
            }
        }
    }

    if mode.includes_quiz() {
        let mut seen_sigs: Vec<(QuizQuestionType, String, Vec<String>, String)> = base
            .quiz_questions
            .iter()
            .map(|q| {
                (
                    q.question_type,
                    q.question.clone(),
                    q.options.clone(),
                    generated_question_correct_answer_text(q),
                )
            })
            .collect();

        for q in supplement.quiz_questions {
            let cand_answer = generated_question_correct_answer_text(&q);
            let cand_sig = QuizSignatureInput {
                question_type: q.question_type,
                question: &q.question,
                options: &q.options,
                correct_answer_text: cand_answer.clone(),
            };
            let is_dup = seen_sigs.iter().any(|(q_type, q_text, q_opts, ans_text)| {
                let existing_sig = QuizSignatureInput {
                    question_type: *q_type,
                    question: q_text,
                    options: q_opts,
                    correct_answer_text: ans_text.clone(),
                };
                is_near_duplicate_quiz_question(&cand_sig, &existing_sig)
            });
            if !is_dup {
                seen_sigs.push((q.question_type, q.question.clone(), q.options.clone(), cand_answer));
                base.quiz_questions.push(q);
            }
        }
    }

    base
}

fn normalize_quiz_question(q: GeneratedQuizQuestion) -> Option<GeneratedQuizQuestion> {
    let question = strip_leading_question_number(q.question.trim()).trim().to_owned();
    let rationale = q.rationale.trim().to_owned();
    if question.is_empty() || rationale.is_empty() || has_chunk_leak_phrase(&question) {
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
                    accepted_answers: Vec::new(),
                    rationale,
                })
            } else if indices.len() >= 2 && indices.len() < options.len() && options.len() >= 3 {
                let correct_index = indices[0];
                Some(GeneratedQuizQuestion {
                    question_type: QuizQuestionType::MultipleSelect,
                    question,
                    options,
                    correct_index,
                    correct_indices: indices,
                    matching_pairs: Vec::new(),
                    accepted_answers: Vec::new(),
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

            if indices.len() < 2 || indices.len() >= options.len() {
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
                accepted_answers: Vec::new(),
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
                accepted_answers: Vec::new(),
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
                accepted_answers: Vec::new(),
                rationale,
            })
        }
        QuizQuestionType::ShortAnswer => {
            let mut seen = HashSet::new();
            let mut accepted_answers = Vec::new();
            for ans in q.accepted_answers {
                let trimmed = ans.trim();
                if !trimmed.is_empty() && seen.insert(trimmed.to_ascii_lowercase()) {
                    accepted_answers.push(trimmed.to_owned());
                }
            }
            if accepted_answers.is_empty() {
                return None;
            }
            accepted_answers.truncate(8);

            Some(GeneratedQuizQuestion {
                question_type: QuizQuestionType::ShortAnswer,
                question,
                options: Vec::new(),
                correct_index: 0,
                correct_indices: Vec::new(),
                matching_pairs: Vec::new(),
                accepted_answers,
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
    let mut seen_options = HashSet::new();
    for opt in raw_options {
        let trimmed = strip_leading_option_prefix(opt.trim()).trim();
        if trimmed.is_empty() || is_banned_shuffle_unsafe_option(trimmed) {
            return None;
        }
        if !seen_options.insert(trimmed.to_ascii_lowercase()) {
            return None;
        }
        options.push(trimmed.to_owned());
    }

    Some(options)
}

fn strip_leading_option_prefix(text: &str) -> &str {
    let trimmed = text.trim_start();
    if let Some(after_paren) = trimmed.strip_prefix('(') {
        let mut chars = after_paren.chars();
        if let Some(letter) = chars.next()
            && matches!(letter, 'A'..='F' | 'a'..='f')
            && chars.next() == Some(')')
        {
            let rest = chars.as_str().trim_start();
            if !rest.is_empty() {
                return rest;
            }
        }
        return text;
    }

    let mut chars = trimmed.chars();
    let Some(letter) = chars.next() else {
        return text;
    };
    if !matches!(letter, 'A'..='F' | 'a'..='f') {
        return text;
    }
    let Some(delim) = chars.next() else {
        return text;
    };
    if !matches!(delim, '.' | ')' | ':') {
        return text;
    }
    let after_delim = chars.as_str();
    if !after_delim.chars().next().is_some_and(char::is_whitespace) {
        return text;
    }
    let rest = after_delim.trim_start();
    if rest.is_empty() { text } else { rest }
}

fn is_banned_shuffle_unsafe_option(option: &str) -> bool {
    let normalized = option
        .trim()
        .trim_end_matches('.')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();

    matches!(
        normalized.as_str(),
        "all of the above"
            | "none of the above"
            | "all of the below"
            | "none of the below"
            | "all of these"
            | "none of these"
            | "both a and b"
            | "both b and c"
            | "both a and c"
            | "a and b"
            | "b and c"
            | "a and c"
    )
}

fn has_chunk_leak_phrase(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    [
        "in this chunk",
        "this excerpt",
        "the provided chunk",
        "the previous chunk",
        "the next chunk",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase))
}

#[derive(Clone, Debug)]
pub struct QuizSignatureInput<'a> {
    pub question_type: QuizQuestionType,
    pub question: &'a str,
    pub options: &'a [String],
    pub correct_answer_text: String,
}

pub fn quiz_question_correct_answer_text(question: &QuizQuestion) -> String {
    if question.question_type == QuizQuestionType::Matching {
        return question
            .matching_pairs
            .0
            .iter()
            .map(|p| format!("{} {}", p.left, p.right))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if question.question_type == QuizQuestionType::ShortAnswer {
        return question.accepted_answers.0.join(" / ");
    }

    question
        .resolved_correct_indices()
        .into_iter()
        .filter_map(|idx| question.options.0.get(idx).map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn generated_question_correct_answer_text(question: &GeneratedQuizQuestion) -> String {
    if question.question_type == QuizQuestionType::Matching {
        return question
            .matching_pairs
            .iter()
            .map(|p| format!("{} {}", p.left, p.right))
            .collect::<Vec<_>>()
            .join(" ");
    }
    if question.question_type == QuizQuestionType::ShortAnswer {
        return question.accepted_answers.join(" / ");
    }

    let indices = if question.correct_indices.is_empty() {
        vec![question.correct_index]
    } else {
        question.correct_indices.clone()
    };

    indices
        .into_iter()
        .filter_map(|idx| question.options.get(usize::from(idx)).map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn is_near_duplicate_flashcard(
    candidate_front: &str,
    candidate_back: &str,
    existing_front: &str,
    existing_back: &str,
) -> bool {
    if normalized_dedupe_key(candidate_front) == normalized_dedupe_key(existing_front) {
        return true;
    }

    let cand_front_tokens = content_tokens(candidate_front);
    let exist_front_tokens = content_tokens(existing_front);
    if cand_front_tokens.len() < 3 || exist_front_tokens.len() < 3 {
        return false;
    }
    if jaccard_similarity(&cand_front_tokens, &exist_front_tokens) < 0.80 {
        return false;
    }

    let cand_back_tokens = content_tokens(candidate_back);
    let exist_back_tokens = content_tokens(existing_back);
    if cand_back_tokens.is_empty() || exist_back_tokens.is_empty() {
        return candidate_back.trim().eq_ignore_ascii_case(existing_back.trim());
    }
    jaccard_similarity(&cand_back_tokens, &exist_back_tokens) >= 0.55
}

pub fn is_near_duplicate_quiz_question(candidate: &QuizSignatureInput<'_>, existing: &QuizSignatureInput<'_>) -> bool {
    if normalized_dedupe_key(candidate.question) == normalized_dedupe_key(existing.question) {
        return true;
    }
    if candidate.question_type != existing.question_type {
        return false;
    }

    if !quiz_answers_match(&candidate.correct_answer_text, &existing.correct_answer_text) {
        return false;
    }

    let cand_stem = normalize_stem_for_containment(candidate.question);
    let exist_stem = normalize_stem_for_containment(existing.question);
    if cand_stem.chars().count() >= 18
        && exist_stem.chars().count() >= 18
        && (cand_stem.contains(&exist_stem) || exist_stem.contains(&cand_stem))
    {
        return true;
    }

    let cand_q_tokens = content_tokens(candidate.question);
    let exist_q_tokens = content_tokens(existing.question);

    if matches!(
        candidate.question_type,
        QuizQuestionType::SingleChoice | QuizQuestionType::MultipleSelect
    ) && cand_q_tokens.len() >= 3
        && exist_q_tokens.len() >= 3
        && have_identical_option_set(candidate.options, existing.options)
    {
        let stem_jaccard = jaccard_similarity(&cand_q_tokens, &exist_q_tokens);
        let min_len = cand_q_tokens.len().min(exist_q_tokens.len());
        let intersection = cand_q_tokens.intersection(&exist_q_tokens).count();
        let containment = intersection as f64 / min_len as f64;
        if stem_jaccard >= 0.50 || containment >= 0.70 {
            return true;
        }
    }

    if cand_q_tokens.len() < 3 || exist_q_tokens.len() < 3 {
        return false;
    }
    jaccard_similarity(&cand_q_tokens, &exist_q_tokens) >= 0.80
}

fn quiz_answers_match(cand_answer: &str, exist_answer: &str) -> bool {
    let cand_norm = normalized_dedupe_key(cand_answer);
    let exist_norm = normalized_dedupe_key(exist_answer);
    if !cand_norm.is_empty() && cand_norm == exist_norm {
        return true;
    }
    let cand_ans_tokens = content_tokens(cand_answer);
    let exist_ans_tokens = content_tokens(exist_answer);
    if cand_ans_tokens.len() <= 1 && exist_ans_tokens.len() <= 1 {
        return false;
    }
    if cand_ans_tokens.is_empty() || exist_ans_tokens.is_empty() {
        return cand_answer.trim().eq_ignore_ascii_case(exist_answer.trim());
    }
    jaccard_similarity(&cand_ans_tokens, &exist_ans_tokens) >= 0.60
}

fn normalize_stem_for_containment(text: &str) -> String {
    normalized_dedupe_key(text)
        .trim_end_matches(['.', '?', ':', '!', ' '])
        .to_owned()
}

fn have_identical_option_set(a: &[String], b: &[String]) -> bool {
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    let set_a: HashSet<String> = a
        .iter()
        .map(|opt| normalized_dedupe_key(opt))
        .filter(|s| !s.is_empty())
        .collect();
    let set_b: HashSet<String> = b
        .iter()
        .map(|opt| normalized_dedupe_key(opt))
        .filter(|s| !s.is_empty())
        .collect();
    set_a.len() >= 3 && set_a == set_b
}

fn content_tokens(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric() && !matches!(c, '+' | '-' | '/'))
        .map(str::to_ascii_lowercase)
        .filter(|tok| tok.len() >= 2 && !is_dedupe_stopword(tok))
        .collect()
}

fn jaccard_similarity(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let intersection = a.intersection(b).count();
    let union = a.len() + b.len() - intersection;
    intersection as f64 / union.max(1) as f64
}

fn is_dedupe_stopword(tok: &str) -> bool {
    matches!(
        tok,
        "an" | "the"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "in"
            | "on"
            | "of"
            | "to"
            | "for"
            | "with"
            | "and"
            | "or"
            | "by"
            | "as"
            | "at"
            | "it"
            | "its"
            | "this"
            | "that"
            | "these"
            | "those"
            | "what"
            | "which"
            | "how"
            | "why"
            | "when"
            | "where"
            | "who"
            | "does"
            | "do"
            | "did"
            | "can"
            | "could"
            | "would"
            | "should"
            | "true"
            | "false"
    )
}

pub fn assess_lecture_quiz_quality(
    chunk_text: &str,
    context: &ChunkAnalysisContext,
    material: &GeneratedChunkMaterial,
    mode: GenerationMode,
) -> Option<String> {
    if !mode.includes_quiz()
        || context.effective_profile() != SourceProfile::LectureDocument
        || chunk_text.chars().count() < 700
        || context.priority_keywords.len() < 5
        || material.quiz_questions.len() < 3
    {
        return None;
    }

    if material
        .quiz_questions
        .iter()
        .all(|q| q.question_type == QuizQuestionType::TrueFalse)
    {
        return Some(
            "Every generated quiz question was True/False. Replace most of them with realistic situational Single Choice, Multiple Answer, and Matching questions testing the Priority Keywords."
                .to_owned(),
        );
    }

    let choice_questions: Vec<&GeneratedQuizQuestion> = material
        .quiz_questions
        .iter()
        .filter(|q| {
            matches!(
                q.question_type,
                QuizQuestionType::SingleChoice | QuizQuestionType::MultipleSelect
            )
        })
        .collect();

    if choice_questions.len() >= 2
        && !choice_questions
            .iter()
            .any(|q| is_situational_or_applied_stem(&q.question))
    {
        return Some(
            "The single_choice and multiple_select questions are purely shallow definition recall. Rewrite at least 60% of them into realistic 1-3 sentence situational scenarios, troubleshooting cases, or design/trade-off decisions testing the Priority Keywords."
                .to_owned(),
        );
    }

    None
}

fn is_situational_or_applied_stem(stem: &str) -> bool {
    let trimmed = stem.trim();
    let lower = trimmed.to_ascii_lowercase();

    const APPLIED_CUES: [&str; 32] = [
        "a developer",
        "a student",
        "a patient",
        "an engineer",
        "a team",
        "a user",
        "a system",
        "a company",
        "an administrator",
        "a nurse",
        "a clinician",
        "suppose",
        "imagine",
        "scenario",
        "if ",
        "when ",
        "after ",
        "during ",
        "while ",
        "experiencing",
        "troubleshooting",
        "best choice",
        "most likely",
        "what happens",
        "which action",
        "why does",
        "why would",
        "how would",
        "compare",
        "differ",
        "trade-off",
        "instead of",
    ];

    if APPLIED_CUES.iter().any(|cue| lower.contains(cue)) {
        return true;
    }

    if let Some(pos) = trimmed.find(". ") {
        let after = trimmed[pos + 2..].trim();
        if after.chars().count() >= 15 {
            return true;
        }
    }

    false
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoverageGap {
    pub uncovered_keywords: Vec<String>,
    pub needed_quiz: usize,
    pub needed_flashcards: usize,
    pub existing_quiz_stems: Vec<String>,
    pub existing_flashcard_fronts: Vec<String>,
}

pub fn detect_coverage_gap(
    chunk_text: &str,
    context: &ChunkAnalysisContext,
    material: &GeneratedChunkMaterial,
    mode: GenerationMode,
    visual_page_count: Option<usize>,
) -> Option<CoverageGap> {
    if context.effective_profile() == SourceProfile::QuizBank {
        return None;
    }

    let targets = context.coverage_targets(chunk_text, mode, visual_page_count);
    let quiz_under =
        mode.includes_quiz() && targets.quiz_floor > 0 && material.quiz_questions.len() < targets.quiz_floor;
    let cards_under = mode.includes_flashcards()
        && targets.flashcard_floor > 0
        && material.flashcards.len() < targets.flashcard_floor;

    if !quiz_under && !cards_under {
        return None;
    }

    let needed_quiz = if quiz_under {
        targets.min_quiz.saturating_sub(material.quiz_questions.len()).max(2)
    } else {
        0
    };
    let needed_flashcards = if cards_under {
        targets.min_flashcards.saturating_sub(material.flashcards.len()).max(2)
    } else {
        0
    };

    let mut covered_corpus = String::new();
    if mode.includes_quiz() {
        for q in &material.quiz_questions {
            covered_corpus.push(' ');
            covered_corpus.push_str(&q.question);
            for opt in &q.options {
                covered_corpus.push(' ');
                covered_corpus.push_str(opt);
            }
            for pair in &q.matching_pairs {
                covered_corpus.push(' ');
                covered_corpus.push_str(&pair.left);
                covered_corpus.push(' ');
                covered_corpus.push_str(&pair.right);
            }
            for ans in &q.accepted_answers {
                covered_corpus.push(' ');
                covered_corpus.push_str(ans);
            }
            covered_corpus.push(' ');
            covered_corpus.push_str(&q.rationale);
        }
    } else {
        for c in &material.flashcards {
            covered_corpus.push(' ');
            covered_corpus.push_str(&c.front);
            covered_corpus.push(' ');
            covered_corpus.push_str(&c.back);
        }
    }
    let corpus_lower = covered_corpus.to_ascii_lowercase();

    let uncovered_keywords: Vec<String> = context
        .priority_keywords
        .iter()
        .filter(|kw| !keyword_appears_in_corpus(kw, &corpus_lower))
        .cloned()
        .collect();

    let existing_quiz_stems: Vec<String> = material
        .quiz_questions
        .iter()
        .take(20)
        .map(|q| truncate_chars(&q.question, 110))
        .collect();
    let existing_flashcard_fronts: Vec<String> = material
        .flashcards
        .iter()
        .take(20)
        .map(|c| truncate_chars(&c.front, 110))
        .collect();

    Some(CoverageGap {
        uncovered_keywords,
        needed_quiz,
        needed_flashcards,
        existing_quiz_stems,
        existing_flashcard_fronts,
    })
}

fn keyword_appears_in_corpus(keyword: &str, corpus_lower: &str) -> bool {
    let lower = keyword.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if corpus_lower.contains(&lower) {
        return true;
    }
    if let Some(open) = lower.find('(')
        && let Some(close_rel) = lower[open + 1..].find(')')
    {
        let main_part = lower[..open].trim();
        let paren_part = lower[open + 1..open + 1 + close_rel].trim();
        if (!main_part.is_empty() && corpus_lower.contains(main_part))
            || (paren_part.len() >= 2 && corpus_lower.contains(paren_part))
        {
            return true;
        }
    }
    false
}

pub fn coverage_expansion_prompt(
    gap: &CoverageGap,
    context: &ChunkAnalysisContext,
    mode: GenerationMode,
    page_range: Option<(u32, u32)>,
) -> String {
    let mut out = String::from(
        "Your previous output only sampled a small fraction of this study material. Generate ONLY ADDITIONAL, non-overlapping items covering the untested concepts, details, tables, diagrams, and stages.\n",
    );

    if let Some((start, end)) = page_range {
        let _ = writeln!(out, "Focus strictly on Pages {start}-{end} of the attached PDF.");
    }

    if !gap.uncovered_keywords.is_empty() {
        let _ = writeln!(
            out,
            "Uncovered Priority Keywords: {}",
            gap.uncovered_keywords.join(", ")
        );
    } else if !context.priority_keywords.is_empty() {
        let _ = writeln!(
            out,
            "Priority Keywords to check for untested details: {}",
            context.priority_keywords.join(", ")
        );
    }

    if !gap.existing_quiz_stems.is_empty() && mode.includes_quiz() {
        out.push_str("Already covered quiz questions (DO NOT repeat or paraphrase these):\n");
        for stem in &gap.existing_quiz_stems {
            let _ = writeln!(out, "- {stem}");
        }
    }

    if !gap.existing_flashcard_fronts.is_empty() && mode.includes_flashcards() {
        out.push_str("Already covered flashcard prompts (DO NOT repeat or paraphrase these):\n");
        for front in &gap.existing_flashcard_fronts {
            let _ = writeln!(out, "- {front}");
        }
    }

    match mode {
        GenerationMode::QuizOnly => {
            let max_extra = gap.needed_quiz.saturating_add(3);
            let _ = write!(
                out,
                "Return {}-{} NEW `quiz_questions` only (varied situational `single_choice`, `multiple_select`, `matching`, and <=20% `true_false`) with plausible distractors and valid JSON matching the schema.",
                gap.needed_quiz, max_extra
            );
        }
        GenerationMode::FlashcardsOnly => {
            let max_extra = gap.needed_flashcards.saturating_add(3);
            let _ = write!(
                out,
                "Return {}-{} NEW active-recall `flashcards` only in valid JSON matching the schema.",
                gap.needed_flashcards, max_extra
            );
        }
        GenerationMode::Both => {
            let quiz_part = if gap.needed_quiz > 0 {
                format!(
                    "{}-{} NEW `quiz_questions`",
                    gap.needed_quiz,
                    gap.needed_quiz.saturating_add(3)
                )
            } else {
                "any remaining uncovered `quiz_questions` (or `[]` if complete)".to_owned()
            };
            let cards_part = if gap.needed_flashcards > 0 {
                format!(
                    "{}-{} NEW `flashcards`",
                    gap.needed_flashcards,
                    gap.needed_flashcards.saturating_add(3)
                )
            } else {
                "any remaining uncovered `flashcards` (or `[]` if complete)".to_owned()
            };
            let _ = write!(
                out,
                "Return {cards_part} and {quiz_part} in strictly valid JSON matching the schema."
            );
        }
    }

    out
}

pub fn quality_refinement_retry_prompt(critique: &str, context: &ChunkAnalysisContext, mode: GenerationMode) -> String {
    let keywords = if context.priority_keywords.is_empty() {
        String::new()
    } else {
        format!(
            " Priority Keywords to assess: {}.",
            context.priority_keywords.join(", ")
        )
    };
    let mode_note = match mode {
        GenerationMode::Both => "Keep complete active-recall flashcards and upgrade the quiz questions.",
        GenerationMode::QuizOnly => "Return upgraded quiz_questions only.",
        GenerationMode::FlashcardsOnly => "Return upgraded flashcards only.",
    };

    format!(
        "Quality critique of your previous draft: {critique}{keywords} \
         {mode_note} Ensure distractors are plausible domain misconceptions, vary correct_indices, \
         avoid 'All/None of the above', and output strictly valid JSON matching the schema."
    )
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
