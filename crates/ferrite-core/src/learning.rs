use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

/// Local user frequency data used to adjust candidate ordering.
#[derive(Debug, Default, PartialEq, Eq, Clone)]
pub struct LearningStore {
    counts: HashMap<String, u64>,
}

impl LearningStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds one selection for `word`.
    pub fn record(&mut self, word: &str) {
        let count = self.counts.entry(word.to_owned()).or_default();
        *count = count.saturating_add(1);
    }

    pub fn frequency(&self, word: &str) -> u64 {
        self.counts.get(word).copied().unwrap_or_default()
    }

    /// Removes all learned frequencies.
    pub fn clear(&mut self) {
        self.counts.clear();
    }

    /// Loads learning data from `path`; a missing file yields an empty store.
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::new()),
            Err(error) => return Err(error),
        };
        Self::from_text(&text)
    }

    /// Saves learning data to `path`, creating parent directories as needed.
    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let temp_path = path.with_extension("tsv.tmp");
        fs::write(&temp_path, self.to_text())?;
        fs::rename(temp_path, path)
    }

    /// Parses TSV lines of `word<TAB>count`.
    pub fn from_text(text: &str) -> io::Result<Self> {
        let mut store = Self::new();
        for (index, raw) in text.lines().enumerate() {
            let line_number = index + 1;
            let line = raw.trim_end_matches('\r');
            if line.trim().is_empty() {
                continue;
            }
            let invalid = |reason: &str| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid learning line {line_number}: {reason}"),
                )
            };
            let Some((word, count)) = line.split_once('\t') else {
                return Err(invalid("expected word<TAB>count"));
            };
            let word = unescape_word(word).ok_or_else(|| invalid("malformed escape"))?;
            if word.is_empty() {
                return Err(invalid("empty word"));
            }
            let count = count
                .parse::<u64>()
                .map_err(|_| invalid("count is not an unsigned integer"))?;
            if count == 0 {
                return Err(invalid("count must be positive"));
            }
            let entry = store.counts.entry(word).or_default();
            *entry = entry.saturating_add(count);
        }
        Ok(store)
    }

    /// Serializes the learning data deterministically, sorted by word.
    pub fn to_text(&self) -> String {
        let mut entries: Vec<_> = self.counts.iter().collect();
        entries.sort_by(|left, right| left.0.cmp(right.0));
        let mut text = String::new();
        for (word, count) in entries {
            text.push_str(&escape_word(word));
            text.push('\t');
            text.push_str(&count.to_string());
            text.push('\n');
        }
        text
    }
}

fn escape_word(word: &str) -> String {
    let mut escaped = String::with_capacity(word.len());
    for character in word.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\t' => escaped.push_str("\\t"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn unescape_word(escaped: &str) -> Option<String> {
    let mut word = String::with_capacity(escaped.len());
    let mut characters = escaped.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            word.push(character);
            continue;
        }
        match characters.next()? {
            '\\' => word.push('\\'),
            't' => word.push('\t'),
            'n' => word.push('\n'),
            'r' => word.push('\r'),
            _ => return None,
        }
    }
    Some(word)
}

#[cfg(test)]
mod tests {
    use super::LearningStore;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn temp_path(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("tmp")
            .join(format!("ferrite-learning-test-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir created");
        dir.join(format!("{name}.tsv"))
    }

    #[test]
    fn records_local_frequency() {
        let mut store = LearningStore::new();
        store.record("你好");
        store.record("你好");
        assert_eq!(store.frequency("你好"), 2);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_path("roundtrip.tsv");
        let mut store = LearningStore::new();
        store.record("你好");
        store.record("你好");
        store.record("你号");
        store.record("tab\tword");
        store.save(&path).expect("learning saves");
        assert_eq!(LearningStore::load(&path).expect("learning loads"), store);
        fs::remove_file(&path).expect("temp file removed");
    }

    #[test]
    fn missing_file_loads_empty_store() {
        let path = temp_path("missing.tsv");
        assert_eq!(
            LearningStore::load(&path).expect("missing file loads empty"),
            LearningStore::new()
        );
    }

    #[test]
    fn clear_empties_store() {
        let mut store = LearningStore::new();
        store.record("你好");
        store.clear();
        assert_eq!(store.frequency("你好"), 0);
        assert!(store.to_text().is_empty());
    }

    #[test]
    fn rejects_malformed_lines() {
        for text in ["你好\n", "你好\t0\n", "你好\tx\n", "\t1\n", "bad\\q\t1\n"] {
            assert!(
                LearningStore::from_text(text).is_err(),
                "should reject {text:?}"
            );
        }
    }
}
