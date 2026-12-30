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
        Self {
            composition: Composition::new(),
            dictionary,
            learning: LearningStore::new(),
            candidates: Vec::new(),
        }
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
        self.candidates.sort_by_key(|candidate| {
            -(self.learning.frequency(candidate.text()) as i64) * 100 + candidate.score()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::Engine;
    use crate::dictionary::Dictionary;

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
}
