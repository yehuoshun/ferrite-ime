use super::{CandidateWindowLayout, CandidateWindowMetrics, CandidateWindowTheme, Rect};
use ferrite_config::Theme;

fn area() -> Rect {
    Rect::new(0, 0, 1920, 1040)
}

#[test]
fn theme_resolution_follows_explicit_and_system_choice() {
    assert_eq!(
        CandidateWindowTheme::for_theme(Theme::Light, true),
        CandidateWindowTheme::LIGHT
    );
    assert_eq!(
        CandidateWindowTheme::for_theme(Theme::Dark, false),
        CandidateWindowTheme::DARK
    );
    assert_eq!(
        CandidateWindowTheme::for_theme(Theme::System, true),
        CandidateWindowTheme::DARK
    );
    assert_eq!(
        CandidateWindowTheme::for_theme(Theme::System, false),
        CandidateWindowTheme::LIGHT
    );
}

#[test]
fn layout_places_items_under_anchor_and_hit_tests_each_item() {
    let metrics = CandidateWindowMetrics::default();
    let anchor = Rect::new(100, 100, 102, 120);
    let layout = CandidateWindowLayout::compute(anchor, area(), &[40, 60], 20, 2, &metrics);

    assert_eq!(layout.bounds.left, 100);
    assert_eq!(layout.bounds.top, 120 + metrics.anchor_offset);
    assert_eq!(layout.items.len(), 2);
    assert_eq!(layout.items[0], Rect::new(108, 132, 148, 160));
    assert_eq!(layout.items[1], Rect::new(152, 132, 212, 160));
    assert_eq!(layout.hit_test(110, 140), Some(0));
    assert_eq!(layout.hit_test(160, 140), Some(1));
    assert_eq!(layout.hit_test(260, 140), None);
    assert_eq!(layout.hit_test(110, 200), None);
}

#[test]
fn layout_flips_above_anchor_when_bottom_work_area_is_exhausted() {
    let metrics = CandidateWindowMetrics::default();
    let anchor = Rect::new(100, 900, 102, 1000);
    let layout = CandidateWindowLayout::compute(anchor, area(), &[40], 20, 1, &metrics);
    let height = metrics.padding * 2 + metrics.item_height;
    assert_eq!(layout.bounds.top, 900 - metrics.anchor_offset - height);
    assert_eq!(layout.bounds.bottom, 896);
}

#[test]
fn layout_clamps_horizontally_and_vertically_inside_work_area() {
    let metrics = CandidateWindowMetrics::default();
    let work = Rect::new(0, 0, 500, 400);
    let anchor = Rect::new(-20, -20, 0, -8);
    let layout = CandidateWindowLayout::compute(anchor, work, &[80, 80, 80], 20, 3, &metrics);
    assert_eq!(layout.bounds.left, metrics.screen_margin);
    assert_eq!(layout.bounds.top, metrics.screen_margin);
    assert!(layout.bounds.right <= work.right - metrics.screen_margin);

    let anchor = Rect::new(480, 380, 482, 390);
    let layout = CandidateWindowLayout::compute(anchor, work, &[200], 20, 2, &metrics);
    assert!(layout.bounds.right <= work.right - metrics.screen_margin);
    assert!(layout.bounds.bottom <= work.bottom - metrics.screen_margin);
}

#[test]
fn page_block_is_only_allocated_for_multiple_pages() {
    let metrics = CandidateWindowMetrics::default();
    let anchor = Rect::new(0, 0, 10, 10);
    let single = CandidateWindowLayout::compute(anchor, area(), &[40], 20, 1, &metrics);
    let multiple = CandidateWindowLayout::compute(anchor, area(), &[40], 20, 2, &metrics);
    assert_eq!(
        single.bounds.width() + metrics.page_gap + 20,
        multiple.bounds.width()
    );
}
