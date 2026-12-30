/// The current pinyin composition being entered by the user.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Composition {
    text: String,
}

impl Composition {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, input: char) {
        if input.is_ascii_alphabetic() {
            self.text.push(input.to_ascii_lowercase());
        }
    }

    pub fn pop(&mut self) -> Option<char> {
        self.text.pop()
    }

    pub fn clear(&mut self) {
        self.text.clear();
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::Composition;

    #[test]
    fn accepts_ascii_letters_in_lowercase() {
        let mut composition = Composition::new();
        composition.push('N');
        composition.push('i');
        assert_eq!(composition.as_str(), "ni");
    }

    #[test]
    fn ignores_non_ascii_pinyin_input() {
        let mut composition = Composition::new();
        for input in ['n', 'i', '3', '-', ' ', '你', 'é'] {
            composition.push(input);
        }
        assert_eq!(composition.as_str(), "ni");
    }

    #[test]
    fn backspace_removes_one_letter() {
        let mut composition = Composition::new();
        composition.push('n');
        composition.push('i');
        assert_eq!(composition.pop(), Some('i'));
        assert_eq!(composition.as_str(), "n");
    }
}
