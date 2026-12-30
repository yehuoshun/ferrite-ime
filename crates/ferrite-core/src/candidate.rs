/// A candidate text and its ranking score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    text: String,
    score: i64,
}

impl Candidate {
    pub fn new(text: impl Into<String>, score: i64) -> Self {
        Self {
            text: text.into(),
            score,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn score(&self) -> i64 {
        self.score
    }
}

#[cfg(test)]
mod tests {
    use super::Candidate;

    #[test]
    fn exposes_text_and_score() {
        let candidate = Candidate::new("你好", 10);
        assert_eq!(candidate.text(), "你好");
        assert_eq!(candidate.score(), 10);
    }
}
