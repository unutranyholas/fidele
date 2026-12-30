//! The rows of a file tree: folders first, each level in the order its files are listed in. A folder with nothing
//! but another folder in it is one row with that one.

use crate::api::{Edits, Progress};
use std::iter::successors;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    /// None until they are counted.
    pub lines: Option<Progress>,
    /// None are told of outside a diff.
    pub edits: Edits,
}

#[derive(Debug, Default)]
pub struct Folder {
    path: String,
    name: String,
    /// Of all files in it.
    lines: Progress,
    edits: Edits,
    folders: Vec<Self>,
    files: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    pub name: String,
    pub depth: usize,
    pub kind: Kind,
    pub lines: Progress,
    pub edits: Edits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Folder { open: bool },
}

impl Row {
    pub fn is_folder(&self) -> bool {
        self.kind != Kind::File
    }
}

impl Folder {
    /// `under` is what all paths start with; rows have whole paths, and names of what comes after it.
    pub fn of<'a>(under: &str, files: impl IntoIterator<Item = &'a File>) -> Self {
        let mut root = Self { path: under.to_owned(), ..Self::default() };

        for File { path, lines, edits } in files {
            let lines = lines.unwrap_or_default();
            let inside = path.strip_prefix(under).unwrap_or(path);
            let mut folder = &mut root;
            folder.add(lines, *edits);

            for name in inside.split('/').take(inside.matches('/').count()) {
                folder = folder.inner(name);
                folder.add(lines, *edits);
            }

            folder.files.push(Row {
                path: path.clone(),
                name: inside.rsplit('/').next().unwrap_or_default().to_owned(),
                depth: 0,
                kind: Kind::File,
                lines,
                edits: *edits,
            });
        }

        root.folders = root.folders.into_iter().map(Self::joined).collect();
        root
    }

    /// With the only folder in it, which its row then stands for.
    fn joined(mut self) -> Self {
        self.folders = self.folders.into_iter().map(Self::joined).collect();

        if self.files.is_empty()
            && let [inner] = self.folders.as_mut_slice()
        {
            let mut inner = std::mem::take(inner);
            inner.name = format!("{}/{}", self.name, inner.name);
            return inner;
        }

        self
    }

    /// The folders with rows that a file or a folder lies in, from the outermost one.
    pub fn over<'a>(&'a self, path: &str) -> Vec<&'a str> {
        let inner = |folder: &'a Self| folder.folders.iter().find(|each| is_in(path, &each.path));
        successors(inner(self), |folder| inner(folder)).map(|folder| folder.path.as_str()).collect()
    }

    pub fn lines(&self) -> Progress {
        self.lines
    }

    pub fn edits(&self) -> Edits {
        self.edits
    }

    fn add(&mut self, lines: Progress, edits: Edits) {
        self.lines.seen += lines.seen;
        self.lines.total += lines.total;
        self.edits.deleted += edits.deleted;
        self.edits.added += edits.added;
    }

    fn inner(&mut self, name: &str) -> &mut Self {
        // Files of one folder are listed one after another: it is nearly always the last.
        let at = self.folders.iter().rposition(|each| each.name == name).unwrap_or_else(|| {
            let slash = if self.name.is_empty() { "" } else { "/" };
            let path = format!("{}{slash}{name}", self.path);
            self.folders.push(Self { path, name: name.to_owned(), ..Self::default() });
            self.folders.len() - 1
        });

        &mut self.folders[at]
    }

    /// What shows when these folders are open.
    pub fn rows(&self, is_open: &impl Fn(&str) -> bool) -> Vec<Row> {
        let mut rows = Vec::new();
        self.add_rows(0, is_open, &mut rows);
        rows
    }

    /// The paths of all files from top to bottom, those in folded folders too.
    pub fn all(&self) -> Vec<String> {
        let files = self.rows(&|_| true).into_iter().filter(|row| !row.is_folder());
        files.map(|row| row.path).collect()
    }

    fn add_rows(&self, depth: usize, is_open: &impl Fn(&str) -> bool, rows: &mut Vec<Row>) {
        for folder in &self.folders {
            let open = is_open(&folder.path);

            rows.push(Row {
                path: folder.path.clone(),
                name: folder.name.clone(),
                depth,
                kind: Kind::Folder { open },
                lines: folder.lines,
                edits: folder.edits,
            });

            if open {
                folder.add_rows(depth + 1, is_open, rows);
            }
        }

        rows.extend(self.files.iter().map(|file| Row { depth, ..file.clone() }));
    }
}

/// Whether a file or a folder lies in a folder, at any depth.
pub fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// The names on the way to a folder, each with the path of all files in it.
pub fn steps(under: &str) -> Vec<(&str, &str)> {
    let ends = under.split_inclusive('/').scan(0, |end, name| {
        *end += name.len();
        Some((name.trim_end_matches('/'), *end))
    });

    ends.filter_map(|(name, end)| Some((name, under.get(..end)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::{File, Folder, steps};
    use crate::api::{Edits, Progress};

    fn files() -> Vec<File> {
        let file = |(path, seen): (&str, usize)| File {
            path: path.to_owned(),
            lines: Some(Progress { seen, total: 10 }),
            edits: Edits { deleted: 1, added: seen },
        };

        [("a.ts", 1), ("src/view-model/a.ts", 2), ("src/view/a.ts", 3), ("src/z.ts", 4)].map(file).to_vec()
    }

    fn shown(under: &str, open: &[&str]) -> Vec<String> {
        let files = files();
        let inside = files.iter().filter(|file| file.path.starts_with(under));
        let rows = Folder::of(under, inside).rows(&|path| open.contains(&path));

        rows.into_iter()
            .map(|row| format!("{}{} {}", " ".repeat(row.depth), row.name, row.lines.seen))
            .collect()
    }

    #[test]
    fn folders_come_first_and_count_the_files_in_them() {
        assert_eq!(shown("", &[]), ["src 9", "a.ts 1"]);
    }

    #[test]
    fn a_folder_has_the_edits_of_all_files_in_it() {
        let rows = Folder::of("", &files()).rows(&|_| false);
        let edits: Vec<_> = rows.iter().map(|row| (row.edits.deleted, row.edits.added)).collect();
        assert_eq!(edits, [(3, 9), (1, 1)]);
    }

    /// `view-model` is before `view`, for git compares whole paths.
    #[test]
    fn an_open_folder_shows_what_is_in_it_in_the_order_of_the_list() {
        assert_eq!(shown("", &["src"]), ["src 9", " view-model 2", " view 3", " z.ts 4", "a.ts 1"]);
    }

    #[test]
    fn a_folder_open_inside_a_closed_one_stays_hidden() {
        assert_eq!(shown("", &["src/view"]), ["src 9", "a.ts 1"]);
    }

    #[test]
    fn under_a_folder_names_start_after_it_and_paths_are_whole() {
        assert_eq!(shown("src/", &["src/view"]), ["view-model 2", "view 3", " a.ts 3", "z.ts 4"]);
        assert_eq!(shown("src/vi", &[]), ["ew-model 2", "ew 3"]);
    }

    #[test]
    fn all_files_are_in_the_order_of_the_rows() {
        let all = Folder::of("", &files()).all();
        assert_eq!(all, ["src/view-model/a.ts", "src/view/a.ts", "src/z.ts", "a.ts"]);
    }

    #[test]
    fn each_step_to_a_folder_has_all_files_in_it() {
        assert_eq!(steps("src/app/view/"), [("src", "src/"), ("app", "src/app/"), ("view", "src/app/view/")]);
        assert_eq!(steps("src/vi"), [("src", "src/"), ("vi", "src/vi")]);
        assert_eq!(steps(""), []);
    }

    fn tree(under: &str, paths: &[&str]) -> Folder {
        let file = |path: &&str| File { path: (*path).to_owned(), lines: None, edits: Edits::default() };

        Folder::of(under, &paths.iter().map(file).collect::<Vec<_>>())
    }

    fn names(tree: &Folder) -> Vec<String> {
        tree.rows(&|_| true).into_iter().map(|row| format!("{}{}", " ".repeat(row.depth), row.name)).collect()
    }

    #[test]
    fn folders_with_nothing_else_in_them_are_one_row() {
        let chain = tree("", &["src/app/view/a.ts", "src/app/view/day/b.ts"]);
        assert_eq!(names(&chain), ["src/app/view", " day", "  b.ts", " a.ts"]);

        let fork = tree("", &["src/app/a.ts", "src/server/b.ts"]);
        assert_eq!(names(&fork), ["src", " app", "  a.ts", " server", "  b.ts"]);
    }

    #[test]
    fn joined_folders_are_folded_by_the_path_of_the_last() {
        let tree = tree("packages/", &["packages/app/view/a.ts"]);
        let rows = tree.rows(&|path| path != "packages/app/view");
        assert_eq!(rows.iter().map(|row| row.path.as_str()).collect::<Vec<_>>(), ["packages/app/view"]);
    }

    #[test]
    fn over_a_file_are_the_folders_with_rows() {
        let tree = tree("", &["src/app/view/day/a.ts", "src/app/view/b.ts", "src/app/view-model/c.ts"]);
        assert_eq!(tree.over("src/app/view/day/a.ts"), ["src/app", "src/app/view", "src/app/view/day"]);
        assert_eq!(tree.over("src/app/view/day"), ["src/app", "src/app/view"]);
    }
}
