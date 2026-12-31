use crate::{
    candidate::Candidate, composition::Composition, dictionary::Dictionary, learning::LearningStore,
};

/// Platform-independent input method engine facade.
#[derive(Debug)]
pub struct Engine {
    composition: Composition,
    dictionary: Dictionary,
    learning: LearningStore,
    candidates: Vec<Candidate>,
}

impl Engine {
    pub fn new(dictionary: Dictionary) -> Self {
        Self::with_learning(dictionary, LearningStore::new())
    }

    /// Creates an engine using `learning`, for example loaded from disk.
    pub fn with_learning(dictionary: Dictionary, learning: LearningStore) -> Self {
        Self {
            composition: Composition::new(),
            dictionary,
            learning,
            candidates: Vec::new(),
        }
    }

    /// Creates an engine with the built-in dictionary used by the first demo.
    pub fn with_default_dictionary() -> Self {
        Self::new(Dictionary::with_defaults())
    }

    /// Returns the current learning store.
    pub fn learning(&self) -> &LearningStore {
        &self.learning
    }

    pub fn input(&mut self, input: char) -> &[Candidate] {
        self.composition.push(input);
        self.refresh_candidates();
        &self.candidates
    }

    pub fn backspace(&mut self) -> &[Candidate] {
        self.composition.pop();
        self.refresh_candidates();
        &self.candidates
    }

    pub fn clear(&mut self) {
        self.composition.clear();
        self.candidates.clear();
    }

    pub fn composition(&self) -> &str {
        self.composition.as_str()
    }

    pub fn candidates(&self) -> &[Candidate] {
        &self.candidates
    }

    pub fn select(&mut self, index: usize) -> Option<String> {
        let word = self
            .candidates
            .get(index)
            .map(|candidate| candidate.text().to_owned());
        if let Some(word) = &word {
            self.learning.record(word);
            self.clear();
        }
        word
    }

    fn refresh_candidates(&mut self) {
        self.candidates = self.dictionary.candidates(self.composition.as_str());
        self.candidates.sort_by(|left, right| {
            self.learning
                .frequency(right.text())
                .cmp(&self.learning.frequency(left.text()))
                .then_with(|| right.score().cmp(&left.score()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::Engine;
    use crate::dictionary::Dictionary;
    use crate::learning::LearningStore;

    #[test]
    fn selects_a_candidate_and_clears_composition() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("nihao", ["你好"]);
        let mut engine = Engine::new(dictionary);
        for input in "nihao".chars() {
            engine.input(input);
        }
        assert_eq!(engine.select(0).as_deref(), Some("你好"));
        assert!(engine.composition().is_empty());
    }

    #[test]
    fn default_engine_completes_nihao_flow() {
        let mut engine = Engine::with_default_dictionary();
        for input in "nihao".chars() {
            engine.input(input);
        }

        assert_eq!(engine.composition(), "nihao");
        assert_eq!(engine.candidates()[0].text(), "你好");
        assert_eq!(engine.select(0).as_deref(), Some("你好"));
        assert!(engine.composition().is_empty());
        assert!(engine.candidates().is_empty());
    }

    #[test]
    fn learned_frequency_moves_a_selected_word_to_the_front() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("nihao", ["你好", "你号"]);
        let mut engine = Engine::new(dictionary);

        for input in "nihao".chars() {
            engine.input(input);
        }
        assert_eq!(engine.select(1).as_deref(), Some("你号"));

        for input in "nihao".chars() {
            engine.input(input);
        }
        assert_eq!(engine.candidates()[0].text(), "你号");
    }

    #[test]
    fn engine_uses_supplied_learning_store() {
        let mut dictionary = Dictionary::new();
        dictionary.insert("nihao", ["你好", "你号"]);
        let mut learning = LearningStore::new();
        learning.record("你号");
        let mut engine = Engine::with_learning(dictionary, learning);

        for input in "nihao".chars() {
            engine.input(input);
        }
        assert_eq!(engine.candidates()[0].text(), "你号");
        assert_eq!(engine.learning().frequency("你号"), 1);
    }
}
