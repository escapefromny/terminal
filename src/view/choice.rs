//! What can be done with a block.

use gpui::Action;

use super::{ClearBlocks, Copy, CopyCommand, CopyOutput, FilterBlock, Find};
use crate::screen::BlockId;
use crate::session::SessionScreen;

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
}

/// Choices with a line between each group.
pub(super) const GROUPS: [&[Choice]; 3] = [
    &[
        Choice::Copy,
        Choice::CopyCommand,
        Choice::CopyOutput,
        Choice::CopyFolder,
        Choice::CopyBranch,
    ],
    &[Choice::Find, Choice::Filter],
    &[Choice::Clear],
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
        })
    }

    pub(super) fn is_possible(self, screen: &SessionScreen, id: BlockId) -> bool {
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
            Self::Filter => finished,
            Self::Clear => screen.count() > 1,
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
        assert_eq!((labels.len(), count), (8, 8));
    }
}
