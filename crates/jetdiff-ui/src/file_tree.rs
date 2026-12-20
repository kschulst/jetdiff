//! The file tree on the left, as in IntelliJ's commit dialog. A click on a file selects it,
//! a click on a folder opens or closes it.

use std::rc::Rc;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, Hsla, ImageSource, KeyDownEvent,
    ListAlignment, ListOffset, ListState, Render, Resource, Subscription, TextRun, Window, div,
    font, img, list, prelude::*, px,
};
use jetdiff_app::{Files, file_name};
use jetdiff_files::{ChangedFile, FileStatus, Row, RowKind};

use crate::icons::{branch_icon, chevron_icon, file_icon, folder_icon};
use crate::list::{
    GAP, ListKey, PAD_LEFT, PAD_RIGHT, TEXT_SIZE, list_key, repo_header_line, row_background,
};
use crate::settings::Settings;
use crate::text::SANS;
use crate::theme::UiTheme;

const ICON_SIZE: f32 = 16.;
/// An icon and the gap after it.
const ICON_SLOT: f32 = ICON_SIZE + GAP;
/// One level in puts the row under the folder icon of its parent, past the chevron.
const INDENT: f32 = ICON_SLOT;
const ROW_HEIGHT: f32 = 26.;
const GUIDE_LINE_WIDTH: f32 = 1.;
const REPO_GAP: f32 = 12.;
/// The folder after the name in the flat list takes at most this much of the width, and is cut
/// at the end, so a deep path doesn't make the side panel as wide as the tree.
const MAX_FOLDER_WIDTH: f32 = 140.;

fn gap_above(i: usize, row: &Row) -> f32 {
    if i > 0 && matches!(row.kind, RowKind::Dir { repo: true, .. }) {
        REPO_GAP
    } else {
        0.
    }
}

/// The selected file, an index in the changed files. `None` when the list is empty. The tree and RepoView
/// observe it.
pub struct Selection(pub Option<usize>);

impl Selection {
    pub fn set(&mut self, file: Option<usize>, cx: &mut Context<Self>) {
        self.0 = file;
        cx.notify();
    }
}

pub struct FileTree {
    files: Files,
    selection: Entity<Selection>,
    scroll: ListState,
    /// Follows the zoom in the diff, like the whole UI in IntelliJ.
    scale: f32,
    /// The width the content needs, unscaled. Recomputed when the changed files are replaced.
    content_width: Option<f32>,
    /// Follows `Settings::flat_file_list`, which `t` switches for all views at once.
    flat: bool,
    focus: FocusHandle,
    _selection: Subscription,
}

impl FileTree {
    pub fn new(files: Files, selection: Entity<Selection>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&selection, |this, _, cx| this.reveal(cx));
        Self {
            scroll: ListState::new(files.rows().len(), ListAlignment::Top, px(ROW_HEIGHT)),
            files,
            selection,
            scale: 1.,
            content_width: None,
            flat: false,
            focus: cx.focus_handle(),
            _selection: observe,
        }
    }

    pub fn set_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        self.scale = scale;
        self.scroll.remeasure();
        cx.notify();
    }

    pub fn set_changed_files(&mut self, changed_files: Rc<[ChangedFile]>, cx: &mut Context<Self>) {
        self.files.set_changed_files(changed_files);
        self.refresh_rows();
        self.content_width = None;
        cx.notify();
    }

    pub fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if let Some(next) = self.next_file(forward, cx) {
            self.selection.update(cx, |s, cx| s.set(Some(next), cx));
        }
    }

    fn refresh_rows(&self) {
        let top = self.scroll.logical_scroll_top();
        self.scroll
            .splice(0..self.scroll.item_count(), self.files.rows().len());
        self.scroll.scroll_to(top);
    }

    /// Newly opened folders may not have been measured yet.
    fn reveal_row(&self, row: usize) {
        let rows = self.files.rows();
        if row >= rows.len() {
            return;
        }
        let top = self.scroll.logical_scroll_top();
        let mut bottom = -top.offset_in_item;
        let height = self.scroll.viewport_bounds().size.height;
        for i in top.item_ix..=row {
            bottom += px((ROW_HEIGHT + gap_above(i, &rows[i])) * self.scale);
            if bottom > height {
                break;
            }
            if i == row && (row > top.item_ix || top.offset_in_item == px(0.)) {
                return;
            }
        }
        self.scroll.scroll_to(ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        });
    }

    /// Where `step` goes.
    pub fn next_file(&self, forward: bool, cx: &App) -> Option<usize> {
        self.files.next_file(self.selection.read(cx).0?, forward)
    }

    /// The selected file becomes visible, also when it was selected with the keyboard in a closed folder.
    fn reveal(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.selection.read(cx).0 else {
            return;
        };
        if let Some(row) = self.files.reveal(file) {
            if self.scroll.item_count() != self.files.rows().len() {
                self.refresh_rows();
            }
            self.reveal_row(row);
        }
        cx.notify();
    }

    /// `None` after a folder row, which opened or closed instead.
    fn selected(&mut self, file: Option<usize>, cx: &mut Context<Self>) {
        match file {
            Some(file) => self.selection.update(cx, |s, cx| s.set(Some(file), cx)),
            None => {
                self.refresh_rows();
                cx.notify();
            }
        }
    }

    fn follow_flat_setting(&mut self, cx: &App) {
        let flat = cx.global::<Settings>().flat_file_list;
        if flat == self.flat {
            return;
        }
        self.flat = flat;
        self.files.set_flat(flat);
        self.refresh_rows();
        self.content_width = None;
        if let Some(row) = self
            .selection
            .read(cx)
            .0
            .and_then(|file| self.files.reveal(file))
        {
            self.reveal_row(row);
        }
    }

    /// The width the content needs, unscaled, measured in the font the rows use. `None` without
    /// changed files.
    pub fn content_width(&mut self, window: &Window, cx: &App) -> Option<f32> {
        self.follow_flat_setting(cx);
        if self.files.changed_files().is_empty() {
            return None;
        }
        let flat = self.flat;
        Some(*self.content_width.get_or_insert_with(|| {
            let measure = |text: &str| {
                let run = TextRun {
                    len: text.len(),
                    font: font(SANS),
                    color: Hsla::default(),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window
                    .text_system()
                    .layout_line(text, px(TEXT_SIZE), &[run], None);
                f32::from(line.width)
            };
            content_width(
                self.files.changed_files(),
                &self.files.rows_all_open(),
                flat,
                measure,
            )
        }))
    }

    fn status_color(theme: &UiTheme, status: FileStatus) -> Hsla {
        match status {
            FileStatus::Added => theme.palette.added_pill.text,
            FileStatus::Deleted => theme.palette.deleted_pill.text,
            FileStatus::Modified | FileStatus::Renamed => theme.file_modified,
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = list_key(ev) else {
            return;
        };
        cx.stop_propagation();
        let row = match key {
            ListKey::Down => self.files.move_cursor(true),
            ListKey::Up => self.files.move_cursor(false),
            ListKey::Select if !self.files.rows().is_empty() => {
                let file = self.files.select_at_cursor();
                return self.selected(file, cx);
            }
            ListKey::Select => return,
        };
        self.reveal_row(row);
        cx.notify();
    }

    fn render_row(
        &self,
        i: usize,
        selected: Option<usize>,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = &self.files.rows()[i];
        let theme = cx.global::<Settings>().theme;
        let palette = theme.palette;
        let s = |v: f32| px(v * self.scale);
        // Explicitly Embedded, otherwise GPUI reads `java.svg` as a URI and fetches it over HTTP
        let icon = |path: String| {
            img(ImageSource::Resource(Resource::Embedded(path.into())))
                .size(s(ICON_SIZE))
                .flex_none()
        };
        let is_selected = selected.is_some_and(|file| row.kind == RowKind::File(file));
        let guide_lines = (0..row.depth).map(|level| {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(s(PAD_LEFT
                    + level as f32 * INDENT
                    + (ICON_SIZE - GUIDE_LINE_WIDTH) / 2.))
                .w(s(GUIDE_LINE_WIDTH))
                .bg(palette.tree_guide_line)
        });
        let base = div()
            .id(i)
            .relative()
            .h(s(ROW_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .gap(s(GAP))
            .pl(s(PAD_LEFT + row.depth as f32 * INDENT))
            .pr(s(PAD_RIGHT))
            .whitespace_nowrap()
            .overflow_hidden()
            .children(guide_lines)
            .on_click(cx.listener(move |this, _, _, cx| {
                let file = this.files.select(i);
                this.selected(file, cx)
            }));
        let background = row_background(is_selected, i == self.files.cursor(), focused, &palette);
        let is_repo = matches!(row.kind, RowKind::Dir { repo: true, .. });
        let background = background.or(is_repo.then_some(palette.file_header));
        let base = base.when_some(background, |row, background| row.bg(background));
        let content = match &row.kind {
            // A repo in a workspace is a header over its files
            RowKind::Dir {
                name,
                open,
                repo: true,
                ..
            } => base
                .child(repo_header_line(&palette, self.scale))
                .font_weight(FontWeight::SEMIBOLD)
                .child(icon(chevron_icon(*open)))
                .child(icon(branch_icon()))
                .child(name.clone()),
            RowKind::Dir { name, open, .. } => base
                .text_color(palette.secondary)
                .child(icon(chevron_icon(*open)))
                .child(icon(folder_icon()))
                .child(name.clone()),
            &RowKind::File(file) => {
                let file = &self.files.changed_files()[file];
                let folder = self
                    .flat
                    .then(|| folder(&file.path))
                    .filter(|f| !f.is_empty());
                base.child(icon(file_icon(&file.path)))
                    .child(
                        div()
                            .flex_none()
                            .text_color(Self::status_color(&theme, file.status))
                            .child(file_name(&file.path).to_owned()),
                    )
                    .when_some(file.renamed_from_label(), |row, from| {
                        row.child(div().flex_none().text_color(palette.muted).child(from))
                    })
                    .when_some(folder, |row, folder| {
                        row.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(palette.muted)
                                .child(folder.to_owned()),
                        )
                    })
            }
        };
        let gap = gap_above(i, row);
        if gap > 0. {
            div().pt(s(gap)).child(content).into_any_element()
        } else {
            content.into_any_element()
        }
    }
}

impl Focusable for FileTree {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for FileTree {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_flat_setting(cx);
        let focused = self.focus.is_focused(window);
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key_down))
            .font_family(SANS)
            .text_size(px(TEXT_SIZE * self.scale))
            .text_color(cx.global::<Settings>().theme.palette.primary)
            .child(
                list(
                    self.scroll.clone(),
                    cx.processor(move |this, i, _, cx| {
                        let selected = this.selection.read(cx).0;
                        this.render_row(i, selected, focused, cx).into_any_element()
                    }),
                )
                .size_full(),
            )
    }
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The width that fits all rows with all folders open, unscaled.
fn content_width(
    changed_files: &[ChangedFile],
    rows: &[Row],
    flat: bool,
    measure: impl Fn(&str) -> f32,
) -> f32 {
    rows.iter()
        .map(|row| {
            let content = match &row.kind {
                // The chevron and the folder icon
                RowKind::Dir { name, .. } => 2. * ICON_SLOT + measure(name),
                &RowKind::File(file) => {
                    let file = &changed_files[file];
                    let from = file
                        .renamed_from_label()
                        .map_or(0., |label| GAP + measure(&label));
                    let folder = match folder(&file.path) {
                        "" => 0.,
                        folder if flat => GAP + measure(folder).min(MAX_FOLDER_WIDTH),
                        _ => 0.,
                    };
                    ICON_SLOT + measure(file_name(&file.path)) + from + folder
                }
            };
            PAD_LEFT + row.depth as f32 * INDENT + content
        })
        .fold(0., f32::max)
        + PAD_RIGHT
}

#[cfg(test)]
mod tests {
    use jetdiff_files::Tree;

    use super::*;

    #[gpui::test]
    fn gap_between_repos_is_outside_the_header(cx: &mut gpui::TestAppContext) {
        let files = ["api/a.rs", "web/b.rs"].map(|path| ChangedFile {
            path: path.into(),
            renamed_from: None,
            status: FileStatus::Modified,
        });
        let (tree, cx) = crate::test_app::open(cx, |cx| {
            let selection = cx.new(|_| Selection(None));
            FileTree::new(Files::workspace(files.into()), selection, cx)
        });
        let scroll = tree.read_with(cx, |tree, _| tree.scroll.clone());
        assert_eq!(
            scroll.bounds_for_item(0).unwrap().size.height,
            px(ROW_HEIGHT)
        );
        let web = scroll.bounds_for_item(2).unwrap();
        assert_eq!(web.size.height, px(ROW_HEIGHT + REPO_GAP));
        let gap = gpui::point(web.center().x, web.top() + px(REPO_GAP / 2.));
        cx.simulate_click(gap, Default::default());
        assert_eq!(scroll.item_count(), 4);
        cx.simulate_click(web.center(), Default::default());
        assert_eq!(scroll.item_count(), 3);
        cx.simulate_keystrokes("enter j enter");
        assert_eq!(
            tree.read_with(cx, |tree, cx| tree.selection.read(cx).0),
            Some(1)
        );
    }

    #[test]
    fn width_follows_longest_row() {
        let changed_file = |path: &str| ChangedFile {
            path: path.into(),
            renamed_from: None,
            status: FileStatus::Modified,
        };
        let measure = |text: &str| text.chars().count() as f32 * 10.;
        let edges = PAD_LEFT + PAD_RIGHT;
        // The folder `source` is wider than `a.rs` one level in
        let folder = 2. * ICON_SLOT + 60.;
        let width =
            |files: &[ChangedFile]| content_width(files, &Tree::new(files).rows(), false, measure);
        assert_eq!(width(&[changed_file("source/a.rs")]), edges + folder);
        let long = format!("src/{}.rs", "x".repeat(17));
        let file = INDENT + ICON_SLOT + 200.;
        assert_eq!(width(&[changed_file(&long)]), edges + file);
    }

    #[test]
    fn flat_width_cuts_the_folder() {
        let changed_file = |path: &str| ChangedFile {
            path: path.into(),
            renamed_from: None,
            status: FileStatus::Modified,
        };
        let measure = |text: &str| text.chars().count() as f32 * 10.;
        let edges = PAD_LEFT + PAD_RIGHT;
        let flat_width = |files: &[ChangedFile]| {
            let mut tree = Tree::new(files);
            tree.set_flat(true);
            content_width(files, &tree.rows(), true, measure)
        };
        let deep = format!("{}/a.rs", "x".repeat(40));
        let width = ICON_SLOT + 40. + GAP + MAX_FOLDER_WIDTH;
        assert_eq!(flat_width(&[changed_file(&deep)]), edges + width);
        let top = ICON_SLOT + 40.;
        assert_eq!(flat_width(&[changed_file("a.rs")]), edges + top);
    }
}
