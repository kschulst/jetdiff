use gpui::TestAppContext;

use super::*;
use crate::Settings;
use crate::temp_repo::TempRepo;
use crate::test_app;

fn file_pair(folder: &TempRepo) -> (FilePair, FileDiff) {
    folder.write("left.rs", "fn a() {}\n");
    folder.write("right.rs", "fn a() {\n    1;\n}\n");
    let path = |name: &str| folder.path().join(name).display().to_string();
    let file_pair = FilePair::new(path("left.rs"), path("right.rs"));
    let diff = file_pair.read().unwrap();
    (file_pair, diff)
}

#[gpui::test]
fn v_switches_the_diff_mode(cx: &mut TestAppContext) {
    let folder = TempRepo::new("file-pair");
    let (file_pair, diff) = file_pair(&folder);
    let (view, cx) = test_app::open(cx, |cx| FilePairView::new(file_pair, diff, cx));
    cx.simulate_keystrokes("v");
    assert!(view.read_with(cx, |view, cx| view.diff.read(cx).is_unified()));
}

#[gpui::test]
fn settings_button_only_with_a_settings_host(cx: &mut TestAppContext) {
    let folder = TempRepo::new("settings-button");
    let (file_pair, diff) = file_pair(&folder);
    let (view, cx) = test_app::open(cx, |cx| FilePairView::new(file_pair, diff, cx));
    assert!(cx.debug_bounds("settings").is_none());
    cx.update(|_, cx| cx.global_mut::<Settings>().settings_button = true);
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert!(cx.debug_bounds("settings").is_some());
}
