use super::{plan_action, to_utf16, EditAction, EditOperation, TsfEditSessionContext};
use ferrite_tsf::{CandidateItem, InputMode};
use ferrite_tsf_host::TextServiceContext;
use windows::Win32::UI::TextServices::TF_E_DISCONNECTED;

#[test]
fn plan_selects_edit_action_for_composition_state() {
    let update = EditOperation::UpdateComposition {
        text: to_utf16("ni"),
    };
    let commit = EditOperation::Commit {
        text: to_utf16("你"),
    };
    let clear = EditOperation::ClearComposition;

    assert_eq!(plan_action(&update, true), EditAction::UpdateComposition);
    assert_eq!(plan_action(&update, false), EditAction::StartComposition);
    assert_eq!(plan_action(&commit, true), EditAction::ReplaceComposition);
    assert_eq!(plan_action(&commit, false), EditAction::InsertAtSelection);
    assert_eq!(plan_action(&clear, true), EditAction::ClearAndEnd);
    assert_eq!(plan_action(&clear, false), EditAction::None);
}

#[test]
fn utf16_conversion_keeps_non_bmp_characters() {
    assert_eq!(to_utf16("ni好"), vec![0x6e, 0x69, 0x597d]);
    assert_eq!(to_utf16("😀").len(), 2);
}

#[test]
fn context_without_tsf_context_records_errors_without_panicking() {
    let mut context = TsfEditSessionContext::new();
    let candidates = vec![CandidateItem {
        index: 0,
        text: "你好".to_owned(),
    }];

    context.update_composition("ni", &candidates, 1, 2, 0);
    assert_eq!(context.candidates(), candidates);
    assert_eq!(context.candidate_page(), (1, 2));
    assert_eq!(context.last_error(), Some(TF_E_DISCONNECTED.0));
    assert!(!context.is_composing());

    context.commit_text("你");
    assert_eq!(context.last_error(), Some(TF_E_DISCONNECTED.0));

    context.clear_composition();
    assert!(context.candidates().is_empty());
    assert_eq!(context.candidate_page(), (0, 0));

    context.mode_changed(InputMode::English);
    assert_eq!(context.mode(), Some(InputMode::English));
}
