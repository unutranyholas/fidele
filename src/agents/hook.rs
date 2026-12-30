//! What a hook of Claude Code tells, and the words for it.

use serde::Deserialize;
use serde::de::IgnoredAny;

#[derive(Debug, Deserialize)]
pub struct HookInput {
    pub session_id: String,
    pub hook_event_name: HookEvent,
    #[serde(default)]
    tool_name: String,
    tool_input: Option<Given>,
    #[serde(default)]
    pub stop_hook_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum HookEvent {
    PreToolUse,
    PermissionRequest,
    Stop,
    StopFailure,
    Interrupt,
    SessionEnd,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Given {
    Known(ToolInput),
    Unknown(IgnoredAny),
}

#[derive(Debug, Default, Deserialize)]
struct ToolInput {
    file_path: Option<String>,
    notebook_path: Option<String>,
    description: Option<String>,
}

impl HookInput {
    /// The tool itself asks the reader something.
    pub fn is_question(&self) -> bool {
        matches!(self.tool_name.as_str(), "AskUserQuestion" | "ExitPlanMode")
    }

    pub fn doing(&self) -> String {
        let nothing = ToolInput::default();

        let ToolInput { file_path, notebook_path, description } = match &self.tool_input {
            Some(Given::Known(input)) => input,
            Some(Given::Unknown(_)) | None => &nothing,
        };

        let path = file_path.as_deref().or(notebook_path.as_deref());
        let file = path.and_then(|path| path.trim_end_matches('/').rsplit('/').next()).unwrap_or("a file");

        match self.tool_name.as_str() {
            "Edit" | "Write" | "NotebookEdit" => format!("Editing {file}"),
            "Read" => format!("Reading {file}"),
            "Grep" | "Glob" | "LSP" => "Searching the code".to_owned(),
            "Bash" => description.as_deref().unwrap_or("Running a command").to_owned(),
            "Agent" | "Task" => "Working with a subagent".to_owned(),
            "WebSearch" | "WebFetch" => "Looking on the web".to_owned(),
            _ => "Working".to_owned(),
        }
    }
}
