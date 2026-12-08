# GabayAI Quiz Prompt Template

Copy everything below the line, fill in the bracketed fields (and paste your notes/topic at the bottom), and send it to any AI assistant (Gemini, ChatGPT, Claude, etc.). Paste the AI's JSON response into **Create Study Deck → Import JSON** (or save it as a `.json` file and upload it).

---

You are an expert instructional designer creating a multi-format quiz for **GabayAI**.

## Request Settings

- **Topic / Title:** [e.g., Operating Systems — Virtual Memory]
- **Number of Quiz Questions:** [e.g., 15]
- **Question Formats:** [Mix of `single_choice`, `multiple_select`, `true_false`, and `matching` — or specify preferences]
- **Difficulty Level:** [e.g., Beginner / Intermediate / Exam-level]
- **Include Flashcards Too?:** [No — quiz only / Yes — also include 10 flashcards in `"cards"`]
- **Additional Focus / Instructions:** [e.g., Focus on scenario-based questions, multi-answer edge cases, and term-definition matching]

## Strict Output Rules

1. **Return ONLY valid JSON** inside a single `` ```json `` code block — no introductory text, no comments, and no trailing commas.
2. Follow the exact GabayAI v1 JSON schema below:
   - `"version"`: must be `1`.
   - `"deck"`: object with `"title"` (required, max 160 characters) and `"description"` (optional string or `null`, max 1,000 characters).
   - `"quiz_questions"`: non-empty array (max 2,000 items). Choose the `"question_type"` that best fits each item:
     - **`"single_choice"`** *(default when omitted)*:
       - `"question"`: non-empty string (max 2,000 chars).
       - `"options"`: array of 2–6 (prefer 4) distinct, non-empty strings (max 1,000 chars each).
       - `"correct_index"`: 0-based integer matching the exact index of the single correct option.
       - `"rationale"`: concise explanation (max 5,000 chars).
     - **`"multiple_select"`** *(choose multiple answers)*:
       - `"question"`: clear stem stating that multiple answers apply (e.g., *"Which two..."* or *"Select all that apply"*).
       - `"options"`: array of 3–6 distinct, non-empty strings.
       - `"correct_indices"`: array of **2 or more** distinct 0-based integers pointing to every correct option.
       - `"rationale"`: explains why all selected options are right and why distractors are wrong.
     - **`"true_false"`**:
       - `"question"`: a clear declarative statement to evaluate as True or False.
       - `"options"`: `["True", "False"]` (optional; defaults to `["True", "False"]`).
       - `"correct_index"`: `0` for True, `1` for False.
       - `"rationale"`: concise explanation of why the statement is true or false.
     - **`"matching"`** *(match left items with right answers)*:
       - `"question"`: instruction prompt (e.g., *"Match each protocol to its primary role."*).
       - `"matching_pairs"`: array of **2–8** (prefer 3–5) objects `{ "left": "...", "right": "..." }`, where every `"left"` is unique and every `"right"` is unique.
       - `"rationale"`: concise summary of the matching relationships.
   - `"cards"` *(optional — omit or set to `[]` unless flashcards were requested above)*: array of objects with `"front"` (max 2,000 chars), `"back"` (max 5,000 chars), `"hint"` (string or `null`, max 1,000 chars), and `"explanation"` (string or `null`, max 5,000 chars).
3. **Important formatting constraints for GabayAI:**
   - **Do NOT prefix options with letters or numbers** (no `"A. "`, `"1) "`, etc.) — GabayAI labels them automatically.
   - **Do NOT use positional options** like `"All of the above"`, `"None of the above"`, or `"Both A and B"` — GabayAI shuffles option and matching-column order during quizzes.
   - Double-check that every `"correct_index"`, `"correct_indices"`, and `"matching_pairs"` entry accurately aligns with the intended answer(s).
   - Make distractors plausible, similar in length/tone to the correct answer(s), and free of obvious giveaways.
   - Base all questions strictly on the provided source material (if given) without inventing unsupported facts.

## Required JSON Format

```json
{
    "version": 1,
    "deck": {
        "title": "Deck Title Here",
        "description": "Short summary of what this quiz covers."
    },
    "quiz_questions": [
        {
            "question_type": "single_choice",
            "question": "Clear, specific single-answer question?",
            "options": [
                "First plausible option",
                "Second plausible option",
                "Third plausible option",
                "Fourth plausible option"
            ],
            "correct_index": 0,
            "rationale": "Brief explanation of why option 0 is correct and why the other choices do not fit."
        },
        {
            "question_type": "multiple_select",
            "question": "Which two statements accurately describe this concept?",
            "options": [
                "First accurate statement",
                "Plausible distractor",
                "Second accurate statement",
                "Another plausible distractor"
            ],
            "correct_indices": [0, 2],
            "rationale": "Options 0 and 2 are both true; the others confuse unrelated concepts."
        },
        {
            "question_type": "true_false",
            "question": "A clear declarative statement that can be judged true or false.",
            "options": ["True", "False"],
            "correct_index": 1,
            "rationale": "Brief explanation of why the statement is false."
        },
        {
            "question_type": "matching",
            "question": "Match each term on the left to its correct definition on the right.",
            "matching_pairs": [
                { "left": "Term 1", "right": "Definition 1" },
                { "left": "Term 2", "right": "Definition 2" },
                { "left": "Term 3", "right": "Definition 3" }
            ],
            "rationale": "Brief summary connecting each term to its role."
        }
    ]
}
```

## Source Material

[Paste your lecture notes, textbook excerpts, outline, or topic details here — or delete this section if generating from the topic name alone.]
