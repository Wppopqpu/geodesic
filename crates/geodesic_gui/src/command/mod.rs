//! Command-bar parsing, execution, completion, and history.
//!
//! [`dispatch`] executes geometry commands, [`project`] adds the project-level
//! commands, [`spec`] declares the command table, [`tokens`] splits command
//! text, [`completion`] resolves completions, and [`history`] recalls earlier
//! commands.

mod completion;
mod dispatch;
mod history;
mod parse;
mod project;
mod remaining;
mod spec;
mod tokens;

pub(crate) use completion::{
    CompletionItem, CompletionKind, CompletionState, command_completions, next_completion_index,
    previous_completion_index, replace_completion,
};
#[cfg(test)]
pub(crate) use dispatch::execute_command;
pub(crate) use history::{history_next, history_previous};
pub(crate) use project::execute_project_command;
pub(crate) use spec::commands_for_tool;
#[cfg(test)]
pub(crate) use spec::{command_hint, has_command};
