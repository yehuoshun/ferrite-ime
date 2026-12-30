use std::collections::HashMap;

/// Local user frequency data used to adjust candidate ordering.
#[derive(Debug, Default)]
pub struct LearningStore {
    counts: HashMap<String, u64>,
}

impl LearningStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, word: &str) {
        *self.counts.entry(word.to_owned()).or_default() += 1;
    }

    pub fn frequency(&self, word: &str) -> u64 {
        self.counts.get(word).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::LearningStore;

    #[test]
    fn records_local_frequency() {
        let mut store = LearningStore::new();
        store.record("你好");
        store.record("你好");
        assert_eq!(store.frequency("你好"), 2);
    }
}
