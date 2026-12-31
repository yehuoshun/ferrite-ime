use std::fs;
use std::path::{Path, PathBuf};

use super::{
    Dictionary, DictionaryError, MAX_DICTIONARY_ENTRIES, MAX_DICTIONARY_FILE_BYTES, MAX_WEIGHT,
};

fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
        .join(format!("ferrite-core-dict-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir created");
    dir
}

#[test]
fn returns_words_for_pinyin_in_weight_order() {
    let mut dictionary = Dictionary::new();
    dictionary.insert("nihao", ["你好", "你号"]);
    let candidates = dictionary.candidates("nihao");
    assert_eq!(
        candidates
            .iter()
            .map(|candidate| candidate.text())
            .collect::<Vec<_>>(),
        ["你好", "你号"]
    );
    assert!(dictionary.candidates("missing").is_empty());
}

#[test]
fn bundled_dictionary_contains_real_words() {
    let dictionary = Dictionary::with_defaults();
    let beijing: Vec<String> = dictionary
        .candidates("beijing")
        .iter()
        .map(|candidate| candidate.text().to_owned())
        .collect();
    assert_eq!(beijing[0], "北京");
    assert!(beijing.contains(&"背景".to_owned()));
    assert_eq!(
        dictionary.candidates("zhongguo")[0].text(),
        "中国",
        "常用词应来自真实词库"
    );
    assert_eq!(dictionary.candidates("nihao")[0].text(), "你好");
}

#[test]
fn parses_tsv_with_comments_bom_and_duplicate_weights() {
    let dictionary = Dictionary::from_tsv(
        "\u{feff}# comment\n\nbeijing\t北京\t10\nbeijing\t背景\t20\nbeijing\t北京\t50\n",
    )
    .expect("valid tsv parses");
    let texts: Vec<String> = dictionary
        .candidates("beijing")
        .iter()
        .map(|candidate| candidate.text().to_owned())
        .collect();
    assert_eq!(texts, ["北京", "背景"], "同词保留较高权重");
    assert_eq!(
        dictionary.candidates("beijing")[0].score(),
        50,
        "权重量化为候选分数"
    );
}

#[test]
fn merges_custom_dictionary_file_over_base() {
    let dir = test_dir("merge");
    let path = dir.join("dictionary.tsv");
    fs::write(&path, "beijing\t背景\t99999\ncustom\t自造词\t7\n").expect("custom dict written");
    let dictionary =
        Dictionary::with_defaults_and_optional_file(Some(&path)).expect("custom dictionary merges");
    let texts: Vec<String> = dictionary
        .candidates("beijing")
        .iter()
        .map(|candidate| candidate.text().to_owned())
        .collect();
    assert_eq!(texts[0], "背景", "用户词库可用权重覆盖默认排序");
    assert_eq!(dictionary.candidates("custom")[0].text(), "自造词");
    assert_eq!(
        dictionary.candidates("zhongguo")[0].text(),
        "中国",
        "基础词库仍保留"
    );
    fs::remove_dir_all(&dir).expect("temp dir removed");
}

#[test]
fn missing_custom_dictionary_is_ignored() {
    let dir = test_dir("missing");
    let dictionary = Dictionary::with_defaults_and_optional_file(Some(&dir.join("dictionary.tsv")))
        .expect("missing file is ignored");
    assert_eq!(dictionary.candidates("beijing")[0].text(), "北京");
    fs::remove_dir_all(&dir).expect("temp dir removed");
}

#[test]
fn rejects_malformed_tsv_lines() {
    let cases = [
        ("beijing\t北京\n", "expected pinyin"),
        ("Beijing\t北京\t1\n", "lowercase"),
        ("beijing\t\t1\n", "word must be"),
        ("beijing\t北 京\t1\n", "word must be"),
        ("beijing\t北京\t-1\n", "integer"),
        ("beijing\t北京\tmany\n", "integer"),
        ("beijing\t北京\t1000000001\n", "weight"),
        ("\t北京\t1\n", "pinyin"),
    ];
    for (text, reason) in cases {
        let error = Dictionary::from_tsv(text).expect_err("malformed line must fail");
        assert!(
            matches!(error, DictionaryError::InvalidLine { .. }),
            "expected InvalidLine for {text:?}, got {error:?}"
        );
        assert!(
            error.to_string().contains(reason),
            "error {error} should mention {reason:?}"
        );
    }
    let overflow = Dictionary::from_tsv(&format!("beijing\t北京\t{}\n", MAX_WEIGHT + 1))
        .expect_err("weight above max fails");
    assert!(matches!(overflow, DictionaryError::InvalidLine { .. }));
}

#[test]
fn rejects_oversized_and_too_many_entries() {
    let dir = test_dir("limits");
    let path = dir.join("huge.tsv");
    fs::write(&path, vec![b'x'; (MAX_DICTIONARY_FILE_BYTES + 1) as usize])
        .expect("oversized file written");
    let error = Dictionary::with_defaults_and_optional_file(Some(&path))
        .expect_err("oversized file must fail");
    assert!(matches!(error, DictionaryError::TooLarge { .. }));
    fs::remove_dir_all(&dir).expect("temp dir removed");

    let mut text = String::new();
    for _ in 0..=MAX_DICTIONARY_ENTRIES {
        text.push_str("a\t好\t1\n");
    }
    let error = Dictionary::from_tsv(&text).expect_err("too many entries must fail");
    assert!(matches!(error, DictionaryError::TooManyEntries { .. }));
}
