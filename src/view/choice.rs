//! What can be done with a block.

use gpui::Action;

use super::{ClearBlocks, Copy, CopyCommand, CopyOutput, FilterBlock, Find};
use crate::screen::BlockId;
use crate::session::SessionScreen;
use crate::workspace::ClosePane;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Copy,
    CopyCommand,
    CopyOutput,
    CopyFolder,
    CopyBranch,
    Find,
    Filter,
    Clear,
    /// Offered only where there is more than one.
    ClosePane,
}

/// Choices with a line between each group.
pub(super) const GROUPS: [&[Choice]; 4] = [
    &[
        Choice::Copy,
        Choice::CopyCommand,
        Choice::CopyOutput,
        Choice::CopyFolder,
        Choice::CopyBranch,
    ],
    &[Choice::Find, Choice::Filter],
    &[Choice::Clear],
    &[Choice::ClosePane],
];

impl Choice {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::CopyCommand => "Copy command",
            Self::CopyOutput => "Copy output",
            Self::CopyFolder => "Copy working directory",
            Self::CopyBranch => "Copy git branch",
            Self::Find => "Find in block",
            Self::Filter => "Filter block",
            Self::Clear => "Clear blocks",
            Self::ClosePane => "Close pane",
        }
    }

    /// The action with a shortcut that does the same.
    pub(super) fn action(self) -> Option<Box<dyn Action>> {
        Some(match self {
            Self::Copy => Box::new(Copy),
            Self::CopyCommand => Box::new(CopyCommand),
            Self::CopyOutput => Box::new(CopyOutput),
            Self::CopyFolder | Self::CopyBranch => return None,
            Self::Find => Box::new(Find),
            Self::Filter => Box::new(FilterBlock),
            Self::Clear => Box::new(ClearBlocks),
            Self::ClosePane => Box::new(ClosePane),
        })
    }

    pub(super) fn is_possible(self, screen: &SessionScreen, id: BlockId, is_split: bool) -> bool {
        let Some(block) = screen.block_by_id(id) else {
            return false;
        };
        let finished = !screen.is_live(id);
        let ran = block.info.command.is_some();
        match self {
            Self::Copy => screen.selected().is_some() || finished || ran,
            Self::CopyCommand => ran,
            Self::CopyOutput => ran && block.info.output_row < block.rows,
            Self::CopyFolder => block.info.whereabouts.folder.is_some(),
            Self::CopyBranch => block.info.whereabouts.branch.is_some(),
            Self::Find => true,
            Self::Filter => screen.can_filter(id),
            Self::Clear => screen.count() > 1,
            Self::ClosePane => is_split,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_with_an_action_is_offered_once() {
        let mut labels: Vec<_> = GROUPS.concat().iter().map(|it| it.label()).collect();
        let count = labels.len();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!((labels.len(), count), (9, 9));
    }
}
