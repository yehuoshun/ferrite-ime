use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use crate::candidate::Candidate;

/// Maximum accepted byte size of a user dictionary file.
pub const MAX_DICTIONARY_FILE_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum merged entries accepted in one dictionary.
pub const MAX_DICTIONARY_ENTRIES: usize = 200_000;
/// Maximum byte length of a pinyin key.
pub const MAX_PINYIN_BYTES: usize = 64;
/// Maximum character length of a word.
pub const MAX_WORD_CHARS: usize = 32;
/// Maximum weight accepted in dictionary TSV.
pub const MAX_WEIGHT: u64 = 1_000_000_000;

const BUILT_IN_DICTIONARY: &str = include_str!("../assets/base_dictionary.tsv");
static DEFAULT_DICTIONARY: OnceLock<Dictionary> = OnceLock::new();

/// Errors returned while loading or parsing dictionary data.
#[derive(Debug)]
pub enum DictionaryError {
    Io(io::Error),
    TooLarge { actual: u64, limit: u64 },
    TooManyEntries { limit: usize },
    InvalidLine { line: usize, reason: String },
}

impl fmt::Display for DictionaryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "dictionary I/O error: {error}"),
            Self::TooLarge { actual, limit } => {
                write!(
                    formatter,
                    "dictionary file is {actual} bytes, limit is {limit}"
                )
            }
            Self::TooManyEntries { limit } => {
                write!(formatter, "dictionary has more than {limit} entries")
            }
            Self::InvalidLine { line, reason } => {
                write!(formatter, "invalid dictionary line {line}: {reason}")
            }
        }
    }
}

impl std::error::Error for DictionaryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for DictionaryError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    word: String,
    weight: i64,
}

/// Pinyin-to-word dictionary loaded from TSV data; clones share entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dictionary {
    entries: Arc<HashMap<String, Vec<Entry>>>,
}

impl Default for Dictionary {
    fn default() -> Self {
        Self::new()
    }
}

impl Dictionary {
    pub fn new() -> Self {
        Self {
            entries: Arc::new(HashMap::new()),
        }
    }

    /// Creates the bundled dictionary from the open-source base asset.
    pub fn with_defaults() -> Self {
        DEFAULT_DICTIONARY
            .get_or_init(|| {
                Self::from_tsv(BUILT_IN_DICTIONARY).expect("bundled base dictionary must be valid")
            })
            .clone()
    }

    /// Loads the bundled dictionary, then merges `path` when the file exists.
    pub fn with_defaults_and_optional_file(path: Option<&Path>) -> Result<Self, DictionaryError> {
        let mut dictionary = Self::with_defaults();
        if let Some(path) = path {
            dictionary.merge_file(path)?;
        }
        Ok(dictionary)
    }

    /// Inserts words whose order defines their priority; earlier words win.
    pub fn insert<I, W>(&mut self, pinyin: impl Into<String>, words: I)
    where
        I: IntoIterator<Item = W>,
        W: Into<String>,
    {
        let entries = Arc::make_mut(&mut self.entries);
        let bucket = entries.entry(pinyin.into()).or_default();
        bucket.clear();
        for (index, word) in words.into_iter().enumerate() {
            bucket.push(Entry {
                word: word.into(),
                weight: -(index as i64),
            });
        }
    }

    /// Returns candidates for `pinyin`, highest weight first (stable on ties).
    pub fn candidates(&self, pinyin: &str) -> Vec<Candidate> {
        let Some(entries) = self.entries.get(pinyin) else {
            return Vec::new();
        };
        let mut ordered = entries.clone();
        ordered.sort_by_key(|entry| std::cmp::Reverse(entry.weight));
        ordered
            .into_iter()
            .map(|entry| Candidate::new(entry.word, entry.weight))
            .collect()
    }

    /// Parses TSV dictionary text into an empty dictionary.
    pub fn from_tsv(text: &str) -> Result<Self, DictionaryError> {
        let mut dictionary = Self::new();
        dictionary.merge_tsv(text)?;
        Ok(dictionary)
    }

    /// Merges a user dictionary file; a missing file is ignored.
    pub fn merge_file(&mut self, path: impl AsRef<Path>) -> Result<(), DictionaryError> {
        let path = path.as_ref();
        let metadata = match fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        if metadata.len() > MAX_DICTIONARY_FILE_BYTES {
            return Err(DictionaryError::TooLarge {
                actual: metadata.len(),
                limit: MAX_DICTIONARY_FILE_BYTES,
            });
        }
        self.merge_tsv(&fs::read_to_string(path)?)
    }

    /// Parses TSV text and merges entries into this dictionary, keeping the
    /// higher weight for duplicate pinyin/word pairs.
    pub fn merge_tsv(&mut self, text: &str) -> Result<(), DictionaryError> {
        let parsed = parse_tsv(text)?;
        let entries = Arc::make_mut(&mut self.entries);
        let mut total: usize = entries.values().map(Vec::len).sum();
        for (pinyin, word, weight) in parsed {
            let weight = weight.min(MAX_WEIGHT) as i64;
            let bucket = entries.entry(pinyin).or_default();
            if let Some(existing) = bucket.iter_mut().find(|entry| entry.word == word) {
                existing.weight = existing.weight.max(weight);
            } else {
                if total >= MAX_DICTIONARY_ENTRIES {
                    return Err(DictionaryError::TooManyEntries {
                        limit: MAX_DICTIONARY_ENTRIES,
                    });
                }
                bucket.push(Entry { word, weight });
                total += 1;
            }
        }
        Ok(())
    }
}

fn parse_tsv(text: &str) -> Result<Vec<(String, String, u64)>, DictionaryError> {
    let mut entries = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = if index == 0 {
            raw.trim_start_matches('\u{feff}')
        } else {
            raw
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if entries.len() >= MAX_DICTIONARY_ENTRIES {
            return Err(DictionaryError::TooManyEntries {
                limit: MAX_DICTIONARY_ENTRIES,
            });
        }
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() != 3 {
            return Err(invalid_line(
                line_number,
                "expected pinyin<TAB>word<TAB>weight",
            ));
        }
        let (pinyin, word, weight_text) = (parts[0], parts[1], parts[2]);
        if pinyin.is_empty()
            || pinyin.len() > MAX_PINYIN_BYTES
            || !pinyin.bytes().all(|byte| byte.is_ascii_lowercase())
        {
            return Err(invalid_line(
                line_number,
                "pinyin must be 1-64 lowercase ASCII letters",
            ));
        }
        if word.is_empty()
            || word.chars().count() > MAX_WORD_CHARS
            || word
                .chars()
                .any(|character| character.is_control() || character.is_whitespace())
        {
            return Err(invalid_line(
                line_number,
                "word must be 1-32 non-control, non-whitespace characters",
            ));
        }
        let weight: u64 = weight_text
            .parse()
            .map_err(|_| invalid_line(line_number, "weight must be an integer"))?;
        if weight > MAX_WEIGHT {
            return Err(invalid_line(
                line_number,
                format!("weight must be <= {MAX_WEIGHT}"),
            ));
        }
        entries.push((pinyin.to_owned(), word.to_owned(), weight));
    }
    Ok(entries)
}

fn invalid_line(line: usize, reason: impl Into<String>) -> DictionaryError {
    DictionaryError::InvalidLine {
        line,
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests;
