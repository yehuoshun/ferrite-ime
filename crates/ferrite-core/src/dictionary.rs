use std::collections::HashMap;

use crate::candidate::Candidate;

/// Minimal in-memory dictionary abstraction for the first engine milestone.
#[derive(Debug, Default)]
pub struct Dictionary {
    entries: HashMap<String, Vec<String>>,
}

impl Dictionary {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert<I, W>(&mut self, pinyin: impl Into<String>, words: I)
    where
        I: IntoIterator<Item = W>,
        W: Into<String>,
    {
        self.entries
            .insert(pinyin.into(), words.into_iter().map(Into::into).collect());
    }

    pub fn candidates(&self, pinyin: &str) -> Vec<Candidate> {
        self.entries
            .get(pinyin)
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(index, word)| Candidate::new(word, -(index as i64)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::Dictionary;

    #[test]
    fn returns_words_for_pinyin() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("nihao", ["你好", "你号"]);
        let candidates = dictionary.candidates("nihao");
        assert_eq!(candidates[0].text(), "你好");
        assert_eq!(candidates.len(), 2);
    }
}
