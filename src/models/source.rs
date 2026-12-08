use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::Deck;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Paste,
    Pdf,
    Txt,
    Docx,
    Pptx,
    Ppt,
    Image,
}

#[model]
pub struct Source {
    pub id: u64,
    pub deck_id: u64,
    pub kind: SourceKind,
    pub original_filename: Option<String>,
    #[serde(skip)]
    pub storage_path: Option<String>,
    #[serde(skip)]
    pub raw_text: Option<String>,
    #[serde(skip)]
    pub extracted_text: Option<String>,
    #[default]
    pub char_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub deck: BelongsTo<Deck>,
}
