use super::{AdapterEffect, InputMode, KeyEvent, TsfAdapter};
use ferrite_core::{Dictionary, Engine};

fn paged_adapter(limit: usize) -> TsfAdapter {
    let mut dictionary = Dictionary::new();
    dictionary.insert("nihao", ["你好", "你号", "泥号", "妮好", "尼豪"]);
    let mut adapter = TsfAdapter::new(Engine::new(dictionary), limit);
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    adapter
}

fn candidates_of(effect: &AdapterEffect) -> Vec<(usize, String)> {
    match effect {
        AdapterEffect::UpdateComposition { candidates, .. } => candidates
            .iter()
            .map(|item| (item.index, item.text.clone()))
            .collect(),
        other => panic!("expected composition update, got {other:?}"),
    }
}

#[test]
fn chinese_keys_update_composition_and_candidates() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    assert_eq!(
        adapter.handle_key(KeyEvent::Character('n')),
        AdapterEffect::UpdateComposition {
            text: "n".to_owned(),
            candidates: vec![],
            page: 1,
            page_count: 1,
            highlighted: 0,
        }
    );
    for character in "ihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    assert_eq!(adapter.composition(), "nihao");
    assert_eq!(
        adapter.handle_key(KeyEvent::Digit(1)),
        AdapterEffect::Commit("你好".to_owned())
    );
    assert!(adapter.composition().is_empty());
}

#[test]
fn selection_count_and_learning_track_only_committed_selections() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    assert_eq!(adapter.selection_count(), 0);
    adapter.handle_key(KeyEvent::Digit(1));
    assert_eq!(adapter.selection_count(), 0);
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    adapter.handle_key(KeyEvent::Digit(9));
    assert_eq!(adapter.selection_count(), 0);
    adapter.handle_key(KeyEvent::Digit(1));
    assert_eq!(adapter.selection_count(), 1);
    assert_eq!(adapter.learning().frequency("你好"), 1);
}

#[test]
fn shift_toggles_mode_and_english_characters_commit_directly() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    assert_eq!(
        adapter.handle_key(KeyEvent::Shift),
        AdapterEffect::ModeChanged {
            mode: InputMode::English,
            clear_composition: true,
        }
    );
    assert_eq!(
        adapter.handle_key(KeyEvent::Character('A')),
        AdapterEffect::Commit("A".to_owned())
    );
    assert_eq!(adapter.mode(), InputMode::English);
}

#[test]
fn shift_clears_an_active_composition_before_switching_modes() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    for character in "ni".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }

    assert_eq!(
        adapter.handle_key(KeyEvent::Shift),
        AdapterEffect::ModeChanged {
            mode: InputMode::English,
            clear_composition: true,
        }
    );
    assert!(adapter.composition().is_empty());
}

#[test]
fn escape_clears_composition_and_backspace_refreshes_candidates() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    for character in "ni".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    assert_eq!(adapter.composition(), "ni");
    assert!(matches!(
        adapter.handle_key(KeyEvent::Backspace),
        AdapterEffect::UpdateComposition { text, .. } if text == "n"
    ));
    assert_eq!(
        adapter.handle_key(KeyEvent::Escape),
        AdapterEffect::ClearComposition
    );
    assert!(adapter.composition().is_empty());
}

#[test]
fn candidate_limit_controls_numeric_selection() {
    let mut adapter = TsfAdapter::with_default_engine(1);
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    assert_eq!(adapter.handle_key(KeyEvent::Digit(2)), AdapterEffect::None);
    assert_eq!(
        adapter.handle_key(KeyEvent::Digit(1)),
        AdapterEffect::Commit("你好".to_owned())
    );
}

#[test]
fn page_keys_cycle_through_candidate_pages_and_select_from_current_page() {
    let mut adapter = paged_adapter(2);
    let first = candidates_of(&adapter.handle_key(KeyEvent::PageDown));
    assert_eq!(first, vec![(1, "泥号".to_owned()), (2, "妮好".to_owned())]);
    let effect = adapter.handle_key(KeyEvent::PageDown);
    assert!(matches!(
        effect,
        AdapterEffect::UpdateComposition {
            page: 3,
            page_count: 3,
            ..
        }
    ));
    assert_eq!(candidates_of(&effect), vec![(1, "尼豪".to_owned())]);
    // 已到末页：按键仍被消费（返回更新），但不越界。
    assert!(matches!(
        adapter.handle_key(KeyEvent::PageDown),
        AdapterEffect::UpdateComposition {
            page: 3,
            page_count: 3,
            ..
        }
    ));
    let back = adapter.handle_key(KeyEvent::PageUp);
    assert!(matches!(
        back,
        AdapterEffect::UpdateComposition {
            page: 2,
            page_count: 3,
            ..
        }
    ));
    assert_eq!(
        adapter.handle_key(KeyEvent::Digit(2)),
        AdapterEffect::Commit("妮好".to_owned())
    );
    assert!(adapter.composition().is_empty());
}

#[test]
fn input_and_page_boundaries_reset_or_keep_page_state() {
    let mut adapter = paged_adapter(2);
    assert_eq!(
        candidates_of(&adapter.handle_key(KeyEvent::PageDown)),
        vec![(1, "泥号".to_owned()), (2, "妮好".to_owned())]
    );
    let refreshed = adapter.handle_key(KeyEvent::Backspace);
    assert!(matches!(
        refreshed,
        AdapterEffect::UpdateComposition {
            page: 1,
            page_count: 1,
            ..
        }
    ));
    assert!(matches!(
        adapter.handle_key(KeyEvent::PageUp),
        AdapterEffect::UpdateComposition {
            page: 1,
            page_count: 1,
            ..
        }
    ));
}

#[test]
fn page_keys_are_not_consumed_without_a_composition() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    assert_eq!(adapter.handle_key(KeyEvent::PageDown), AdapterEffect::None);
    assert_eq!(adapter.handle_key(KeyEvent::PageUp), AdapterEffect::None);
}

#[test]
fn space_and_enter_commit_the_highlighted_candidate_or_pass_through() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    assert_eq!(adapter.handle_key(KeyEvent::Space), AdapterEffect::None);
    assert_eq!(adapter.handle_key(KeyEvent::Enter), AdapterEffect::None);
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    assert_eq!(
        adapter.handle_key(KeyEvent::Space),
        AdapterEffect::Commit("你好".to_owned())
    );
    assert_eq!(adapter.selection_count(), 1);
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    assert_eq!(
        adapter.handle_key(KeyEvent::Enter),
        AdapterEffect::Commit("你好".to_owned())
    );
    assert!(adapter.composition().is_empty());
}

#[test]
fn arrow_keys_move_the_highlight_across_pages_and_commit_selected_candidate() {
    let mut adapter = paged_adapter(2);
    let moved = adapter.handle_key(KeyEvent::Down);
    assert!(matches!(
        moved,
        AdapterEffect::UpdateComposition {
            page: 1,
            highlighted: 1,
            ..
        }
    ));
    let next_page = adapter.handle_key(KeyEvent::Right);
    assert!(matches!(
        next_page,
        AdapterEffect::UpdateComposition {
            page: 2,
            highlighted: 0,
            ..
        }
    ));
    let back = adapter.handle_key(KeyEvent::Up);
    assert!(matches!(
        back,
        AdapterEffect::UpdateComposition {
            page: 1,
            highlighted: 1,
            ..
        }
    ));
    assert_eq!(
        adapter.handle_key(KeyEvent::Enter),
        AdapterEffect::Commit("你号".to_owned())
    );
}

#[test]
fn arrows_and_punctuation_respect_mode_and_composition_state() {
    let mut adapter = TsfAdapter::with_default_engine(5);
    let comma = KeyEvent::Punctuation {
        ascii: ',',
        chinese: '，',
    };
    assert_eq!(
        adapter.handle_key(comma),
        AdapterEffect::Commit("，".to_owned())
    );
    for character in "nihao".chars() {
        adapter.handle_key(KeyEvent::Character(character));
    }
    adapter.handle_key(KeyEvent::Down);
    assert_eq!(
        adapter.handle_key(comma),
        AdapterEffect::Commit("你号，".to_owned())
    );
    adapter.handle_key(KeyEvent::Shift);
    assert_eq!(adapter.handle_key(comma), AdapterEffect::None);
    assert_eq!(
        adapter.handle_key(KeyEvent::Punctuation {
            ascii: ',',
            chinese: '，'
        }),
        AdapterEffect::None
    );
}
