//! Folders shown lately, the last one first.

use crate::windows::placement::Frame;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const RECENT: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub folder: PathBuf,
    /// Of its window.
    pub frame: Option<Frame>,
}

pub fn frame_of(projects: &[Project], folder: &Path) -> Option<Frame> {
    projects.iter().find(|each| each.folder == folder)?.frame
}

/// Puts a project first, with the frame it had when none is given.
pub fn remembered(projects: &[Project], Project { folder, frame }: Project) -> Vec<Project> {
    let frame = frame.or(frame_of(projects, &folder));

    let others: Vec<_> =
        projects.iter().filter(|each| each.folder != folder).take(RECENT - 1).cloned().collect();

    std::iter::once(Project { folder, frame }).chain(others).collect()
}

#[cfg(test)]
mod tests {
    use super::{Project, remembered};
    use crate::windows::placement::Frame;

    const FRAME: Frame = Frame { x: 1., y: 2., width: 300., height: 400. };

    fn project(folder: &str, frame: Option<Frame>) -> Project {
        Project { folder: folder.into(), frame }
    }

    #[test]
    fn a_project_shown_again_comes_first_and_keeps_its_frame() {
        let before = [project("/a", None), project("/b", Some(FRAME))];

        assert_eq!(
            remembered(&before, project("/b", None)),
            [project("/b", Some(FRAME)), project("/a", None)]
        );
    }
}
