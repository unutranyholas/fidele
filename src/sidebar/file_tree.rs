//! A tree of files: those the branch changed, all of a folder, or those of a diff.

use super::cursor::Cursor;
use super::files::{File, Folder, Kind, Row, is_in};
use super::folds::Folds;
use super::row_menu::RowMenu;
use crate::api::{BranchFile, Change, DiffFile, DiffOf, Edits, Progress, Readable};
use crate::asked::Asked;
use crate::look::{self, RowLook};
use crate::mark_menu::{OnFocus, Subject};
use crate::read_slider::{UnreadRange, UnreadSlider, read_words};
use crate::reading::marks::Mark;
use crate::screen::{Area, List, Origin};
use crate::state::State;
use crate::windows::threads::{Places, frame_of};
use crate::workspace::{Next, OWN_LETTERS, Previous};
use gpui_kit::component::ElementExt as _;
use gpui_kit::component::menu::ShowContextMenu;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

/// A tree of more files than this shows its folders folded at first.
const MANY: usize = 1000;

/// The line under the tree, which stands for all it shows.
const ROOT: &str = "";

pub struct FileTree {
    source: Source,
    state: State,
    places: Places,
    slider: Option<Entity<UnreadSlider>>,
    /// The slider's: which files are left, by how much of them is read.
    range: UnreadRange,
    folds: Folds,
    cursor: Cursor,
    /// The front window's file.
    front: Option<String>,
    /// Files with windows opened from here.
    origins: HashSet<String>,
    /// Those left out too, as the server lists them; none until they are loaded.
    files: Option<Vec<File>>,
    /// Of the files that are left.
    tree: Folder,
    rows: Vec<Row>,
    menu: Option<(RowMenu, Subscription)>,
}

/// Whose files a tree has.
#[derive(Clone, PartialEq, Eq)]
pub enum Source {
    /// Those a branch changed, with their changed lines counted; without a name, the one that is checked out.
    Changes { branch: Option<String> },
    /// All in a folder, which has its slash; paths are whole.
    Files { under: String },
    /// None while all changes are listed.
    Diff(Option<DiffOf>),
}

impl Source {
    fn area(&self) -> Area {
        match self {
            Self::Changes { .. } => Area::Side(List::Changes),
            Self::Files { .. } => Area::Side(List::Files),
            Self::Diff(_) => Area::Side(List::DiffFiles),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Changes { .. } => "Changes",
            Self::Files { .. } => "Files",
            Self::Diff(_) => "Changed files",
        }
    }

    /// What its filter's range is kept by; a diff has no filter.
    fn range(&self) -> Option<String> {
        match self {
            Self::Changes { .. } | Self::Files { .. } => Some(format!("unread-range-{}", self.name())),
            Self::Diff(_) => None,
        }
    }

    /// What all paths start with.
    fn under(&self) -> &str {
        match self {
            Self::Files { under } => under,
            Self::Changes { .. } | Self::Diff(_) => "",
        }
    }
}

/// Asks to show a folder alone in the Files tab.
pub struct FocusFolder(pub String);

impl EventEmitter<Asked> for FileTree {}
impl EventEmitter<FocusFolder> for FileTree {}

impl FileTree {
    pub fn new(source: Source, state: State, places: Places, cx: &mut Context<Self>) -> Self {
        let kept = source.range();
        let range = kept.as_ref().and_then(|name| state.kept.get(name)).unwrap_or(UnreadRange::ALL);

        let slider = kept.map(|name| {
            let slider = cx.new(|cx| UnreadSlider::new(range, cx));

            cx.subscribe(&slider, move |this, _, range: &UnreadRange, cx| {
                this.range = *range;
                this.state.kept.set(&name, range);
                this.choose_files(cx);
            })
            .detach();

            slider
        });

        match source {
            Source::Changes { .. } => cx.observe(&state.branch, |this, _, cx| this.load(cx)).detach(),
            Source::Diff(_) => cx.observe(&state.diff_files, |this, _, cx| this.load(cx)).detach(),
            Source::Files { .. } => {
                cx.observe(&state.files, |this, _, cx| this.load(cx)).detach();
                cx.observe(&state.reading, |this, _, cx| this.load(cx)).detach();
            }
        }

        Self {
            folds: Folds::of(source.name(), state.kept.clone()),
            source,
            state,
            places,
            slider,
            range,
            cursor: Cursor::new(look::row_height, cx),
            front: None,
            origins: HashSet::new(),
            files: None,
            tree: Folder::default(),
            rows: Vec::new(),
            menu: None,
        }
    }

    pub fn all(&self) -> Option<Vec<String>> {
        Some(Folder::of(self.source.under(), self.files.as_ref()?).all())
    }

    pub fn shows(&self, path: &str) -> bool {
        self.files.iter().flatten().any(|file| file.path == path && self.is_left(file))
    }

    pub fn row_of(&self, file: &str) -> String {
        let folded = self.tree.over(file).into_iter().find(|folder| !self.is_open(folder));
        folded.unwrap_or(file).to_owned()
    }

    pub fn reveal(&self, file: &str) {
        let row = self.row_of(file);

        if let Some(at) = self.place_of(&row) {
            self.cursor.reveal(at, self.rows.len());
        }
    }

    pub fn show(
        &mut self,
        source: Source,
        front: Option<String>,
        origins: HashSet<String>,
        cx: &mut Context<Self>,
    ) {
        let is_other = self.source != source;
        self.source = source;
        self.front = front;
        self.origins = origins;

        if let Source::Diff(of) = &self.source
            && is_other
        {
            self.state.choose_diff(of.clone(), cx);
        }

        if is_other {
            self.load(cx);
        } else {
            self.choose_files(cx);
        }
    }

    fn listed(&self, cx: &App) -> Option<Vec<File>> {
        match &self.source {
            Source::Changes { .. } => {
                let file = |file: &BranchFile| File {
                    path: file.path.clone(),
                    lines: Some(file.lines),
                    edits: file.edits,
                };

                Some(self.state.branch.read(cx).get()?.iter().map(file).collect())
            }
            Source::Diff(of) => {
                let file = |file: &DiffFile| File {
                    path: file.path.clone(),
                    lines: Some(file.lines),
                    edits: file.edits,
                };

                of.as_ref()?;
                Some(self.state.diff_files.read(cx).get()?.iter().map(file).collect())
            }
            Source::Files { under } => {
                let reading = self.state.reading.read(cx).get();
                let lines = |path: &str| reading?.get(path).copied();

                let files = self.state.files.read(cx).get()?.iter().filter(|path| path.starts_with(under));

                let file =
                    |path: &String| File { path: path.clone(), lines: lines(path), edits: Edits::default() };

                Some(files.map(file).collect())
            }
        }
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let files = self.listed(cx);

        // Until the files of another diff are here, those of the last one stay: the list would blink.
        if files.is_none() && matches!(self.source, Source::Diff(Some(_))) {
            return;
        }

        self.files = files;
        self.choose_files(cx);
    }

    /// The front window's file stays until another comes to the front, though reading takes it out of the range.
    fn is_left(&self, file: &File) -> bool {
        self.range.has(file.lines) || self.front.as_ref() == Some(&file.path)
    }

    fn choose_files(&mut self, cx: &mut Context<Self>) {
        let left = self.files.iter().flatten().filter(|file| self.is_left(file));
        self.tree = Folder::of(self.source.under(), left);
        self.show_rows(cx);
    }

    fn show_rows(&mut self, cx: &mut Context<Self>) {
        self.rows = self.tree.rows(&|folder| self.is_open(folder));
        cx.notify();
    }

    /// Few folders are open at first; of many, only those over the front window's file.
    fn is_open(&self, folder: &str) -> bool {
        let is_small = self.files.as_ref().is_none_or(|files| files.len() <= MANY);
        let is_on_the_way = self.front.as_ref().is_some_and(|front| is_in(front, folder));
        self.folds.is_open(folder, is_small || is_on_the_way)
    }

    fn set_open(&mut self, folders: &[String], open: bool, cx: &mut Context<Self>) {
        let changed: Vec<_> = folders.iter().filter(|folder| self.is_open(folder) != open).cloned().collect();
        self.folds.set(changed, open);
        self.show_rows(cx);
    }

    fn place_of(&self, row: &str) -> Option<usize> {
        self.rows.iter().position(|each| each.path == row)
    }

    /// The row that stands for the front window's file.
    fn front_row(&self) -> Option<String> {
        let front = self.front.as_ref().filter(|front| front.starts_with(self.source.under()))?;
        Some(self.row_of(front))
    }

    /// Where the keyboard is, or comes to first: the front window's row.
    fn cursor_place(&self) -> usize {
        let at_front = || self.place_of(&self.front_row()?);
        self.cursor.key().and_then(|key| self.place_of(key)).or_else(at_front).unwrap_or_default()
    }

    fn press(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(Row { path, kind, .. }) = self.rows.get(at).cloned() else {
            return;
        };

        self.cursor.put(&path);

        match kind {
            Kind::Folder { open } => self.set_open(&[path], !open, cx),
            Kind::File => {
                if let Some(asked) = self.opening(path, cx) {
                    cx.emit(asked);
                }

                cx.notify();
            }
        }
    }

    /// A file the checked out branch added opens as code, any other as what the branch did to it.
    fn opening(&self, path: String, cx: &App) -> Option<Asked> {
        let origin = Origin::Mark { area: self.source.area(), key: path.clone() };
        let is_added = || self.state.branch_file(&path, cx).is_some_and(|file| file.change == Change::Added);

        match &self.source {
            Source::Changes { branch } if branch.is_some() || !is_added() => {
                Some(Asked::Change { path, branch: branch.clone(), origin })
            }
            Source::Changes { .. } | Source::Files { .. } => {
                Some(Asked::Code { path, lines: None, origin: Some(origin) })
            }
            Source::Diff(of) => Some(Asked::DiffFile { of: of.clone()?, path }),
        }
    }

    fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(at) {
            self.cursor.put(&row.path);
            self.cursor.reveal(at, self.rows.len());
            cx.notify();
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at = self.cursor_place();

        let Some(row) = self.rows.get(at).cloned() else {
            return;
        };

        let Modifiers { control, alt, platform, .. } = event.keystroke.modifiers;

        match event.keystroke.key.as_str() {
            _ if control || platform => return,
            "enter" if !alt => self.press(at, cx),
            "right" => match row.kind {
                Kind::File => return,
                Kind::Folder { .. } if alt => self.set_open(&self.folders_from(&row.path), true, cx),
                Kind::Folder { open: false } => self.set_open(&[row.path], true, cx),
                Kind::Folder { open: true } => self.go_to(at + 1, cx),
            },
            "left" => match row.kind {
                Kind::Folder { .. } if alt => self.set_open(&self.folders_from(&row.path), false, cx),
                Kind::Folder { open: true } => self.set_open(&[row.path], false, cx),
                Kind::Folder { open: false } | Kind::File => {
                    let over = self.tree.over(&row.path);

                    let Some(at) = over.last().and_then(|folder| self.place_of(folder)) else {
                        return;
                    };

                    self.go_to(at, cx);
                }
            },
            _ if event.keystroke.key_char.as_deref() == Some("*") => {
                let beside = self.folders_beside(&row.path);
                self.set_open(&beside, true, cx);
            }
            _ => match self.led_by(&event.keystroke) {
                Some(at) => self.go_to(at, cx),
                None => return,
            },
        }

        cx.stop_propagation();
    }

    fn led_by(&mut self, keystroke: &Keystroke) -> Option<usize> {
        let at = self.cursor_place();
        let names: Vec<_> = self.rows.iter().map(|row| row.name.as_str()).collect();
        self.cursor.led_by(keystroke, &names, at)
    }

    /// `]` and `[` go through the files, unless a name here goes on with that sign.
    fn type_sign(&mut self, sign: &str, cx: &mut Context<Self>) {
        let typed = Keystroke { key: sign.into(), key_char: Some(sign.into()), ..Keystroke::default() };

        match self.led_by(&typed) {
            Some(at) => self.go_to(at, cx),
            None => cx.propagate(),
        }
    }

    /// A folder and all folders in it.
    fn folders_from(&self, folder: &str) -> Vec<String> {
        let rows = self.tree.rows(&|_| true).into_iter().filter(Row::is_folder);
        rows.map(|row| row.path).filter(|path| path == folder || is_in(path, folder)).collect()
    }

    fn folders_beside(&self, row: &str) -> Vec<String> {
        let over = |path: &str| self.tree.over(path).pop();
        let beside = self.rows.iter().filter(|each| each.is_folder() && over(&each.path) == over(row));
        beside.map(|row| row.path.clone()).collect()
    }

    /// Of a row, or of all with the path of none.
    fn readable(&self, row: &str) -> Option<Readable> {
        let is_under = |path: &str| row == ROOT || path == row || is_in(path, row);
        let files = self.files.iter().flatten().filter(|file| is_under(&file.path) && self.is_left(file));
        let paths = files.map(|file| file.path.clone()).collect();

        match &self.source {
            Source::Changes { branch } => Some(Readable::Changes { paths, branch: branch.clone() }),
            Source::Files { .. } => Some(Readable::Files { paths }),
            Source::Diff(of) => Some(Readable::Diff { of: of.clone()?, paths: Some(paths) }),
        }
    }

    fn open_menu(
        &mut self,
        row: &str,
        lines: Progress,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(what) = self.readable(row) else {
            return;
        };

        let is_folder = self.rows.iter().any(|each| each.path == row && each.is_folder());

        let focus = is_folder.then(|| -> OnFocus {
            let (tree, folder) = (cx.entity(), row.to_owned());
            Rc::new(move |cx| tree.update(cx, |_, cx| cx.emit(FocusFolder(folder.clone()))))
        });

        let state = self.state.clone();
        let mark = Rc::new(move |mark: Mark, cx: &mut App| state.mark(what.clone(), mark, cx));
        let menu = RowMenu::new(row.to_owned(), Subject { lines, mark, focus }, at, window, cx);

        let closed = cx.subscribe(menu.menu(), |this, menu, _: &DismissEvent, cx| {
            if this.menu.as_ref().is_some_and(|(open, _)| *open.menu() == menu) {
                this.menu = None;
                cx.notify();
            }
        });

        self.menu = Some((menu, closed));
        cx.notify();
    }

    /// From the keyboard it opens under the row.
    fn open_menu_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(self.cursor_place()).cloned() else {
            return;
        };

        let place = Origin::Mark { area: self.source.area(), key: row.path.clone() };

        let Some(frame) = self.places.borrow().start(&place) else {
            return;
        };

        self.open_menu(&row.path, row.lines, point(px(frame.x), px(frame.bottom())), window, cx);
        RowMenu::highlight_first(window);
    }

    fn has_menu(&self, row: &str) -> bool {
        self.menu.as_ref().is_some_and(|(menu, _)| menu.row == row)
    }

    fn total(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let lines = self.tree.lines();

        let slider = self.slider.clone().map(|slider| look::filter_slider().child(slider));

        // The slider stays without the words, which would cover it.
        let counts = look::file_counts(look::code::edits(self.tree.edits(), cx), lines, cx)
            .id("counts")
            .tooltip(move |window, cx| Tooltip::new(read_words(lines)).build(window, cx));

        look::foot_line()
            .id("total")
            .role(Role::Label)
            .aria_label(read_words(lines))
            .aria_value(format!("{}/{}", lines.seen, lines.total))
            .children(slider)
            .child(counts)
            .children(self.has_menu(ROOT).then(|| look::row_ring(cx)))
            .test_support()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_menu(ROOT, lines, event.position, window, cx);
                }),
            )
    }

    fn row(
        &self,
        at: usize,
        is_here: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let row = &self.rows[at];

        let row_look = RowLook {
            is_front: self.front_row().as_ref() == Some(&row.path),
            is_origin: self.origins.iter().any(|origin| self.row_of(origin) == row.path),
            has_ring: self.has_menu(&row.path) || (is_here && self.cursor.is_visible(window)),
        };

        let expanded = match row.kind {
            Kind::File => None,
            Kind::Folder { open } => Some(open),
        };

        let (area, places, path) = (self.source.area(), self.places.clone(), row.path.clone());
        let (lines, menu_row) = (row.lines, row.path.clone());

        // An open folder has the counts of its files under it.
        let (counted, edits) = if expanded == Some(true) { Default::default() } else { (lines, row.edits) };

        let element = look::file_row(row.depth, row_look, cx)
            .id(SharedString::from(row.path.clone()))
            .role(Role::TreeItem)
            .aria_label(row.name.clone())
            .aria_value(format!("{}/{}", lines.seen, lines.total))
            .aria_selected(row_look.is_front)
            .aria_level(row.depth + 1)
            .child(look::row_icon(&row.name, expanded, cx))
            .child(if row.is_folder() {
                look::folder_name(row.name.clone())
            } else {
                look::row_name(row.name.clone())
            })
            .child(look::file_counts(look::code::edits(edits, cx), counted, cx))
            // It would come over the menu.
            .when(!self.has_menu(&row.path), |this| {
                this.tooltip(move |window, cx| Tooltip::new(read_words(lines)).build(window, cx))
            })
            .on_prepaint(move |bounds, _, _| places.borrow_mut().mark_at(area, &path, frame_of(bounds)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.cursor.put(&menu_row);
                    this.cursor.focus.focus(window, cx);
                    this.open_menu(&menu_row, lines, event.position, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                // Enter comes as a click too, but the tree has answered it.
                if !event.is_keyboard() {
                    this.press(at, cx);
                }
            }));

        let element = match expanded {
            Some(expanded) => element.aria_expanded(expanded),
            None => element,
        };

        let element = element.test_support();
        if is_here { self.cursor.hold(element) } else { element }
    }
}

impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.files.is_none() {
            return look::loading(cx).px_4().map(|this| match self.source {
                Source::Changes { .. } | Source::Diff(_) => this.py_3(),
                Source::Files { .. } => this,
            });
        }

        let (places, area) = (self.places.clone(), self.source.area());

        let rows = uniform_list(
            "rows",
            self.rows.len(),
            cx.processor(|this, range: Range<usize>, window, cx| {
                let here = this.cursor_place();
                range.map(|at| this.row(at, at == here, window, cx)).collect()
            }),
        )
        .track_scroll(&self.cursor.scroll);

        look::rest()
            .child(
                look::rest()
                    .key_context(OWN_LETTERS)
                    .track_focus(&self.cursor.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .on_action(cx.listener(|this, _: &Next, _, cx| this.type_sign("]", cx)))
                    .on_action(cx.listener(|this, _: &Previous, _, cx| this.type_sign("[", cx)))
                    .on_action(cx.listener(|this, _: &ShowContextMenu, window, cx| {
                        this.open_menu_at_cursor(window, cx);
                    }))
                    .on_prepaint(move |bounds, _, _| {
                        places.borrow_mut().begin_area(area, frame_of(bounds));
                    })
                    .child(
                        look::rest()
                            .id(self.source.name())
                            .role(Role::Tree)
                            .aria_label(self.source.name())
                            .child(look::rows_box(rows))
                            .test_support(),
                    ),
            )
            .child(look::foot(cx).child(self.total(cx)))
            .children(self.menu.as_ref().map(|(menu, _)| menu.render()))
    }
}
