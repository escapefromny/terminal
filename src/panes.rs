//! How a tab is divided into panes.
//!
//! A tab is a tree. Each split has any number of children side by side or stacked, so splitting
//! twice the same way gives three neighbors rather than a pane nested in another.

use std::collections::HashMap;

use gpui::{Bounds, Pixels, Point, Size, point, px, size};
use serde::{Deserialize, Serialize};

/// Identifies a pane for as long as the window is open.
pub type PaneId = u64;

/// Panes are never made smaller than this by splitting or dragging.
const MIN_WIDTH: Pixels = px(140.0);
const MIN_HEIGHT: Pixels = px(90.0);

/// The line between two panes.
pub const LINE: Pixels = px(1.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    /// Side by side.
    Across,
    /// One above the other.
    Down,
}

impl Axis {
    fn along(self, point: Point<Pixels>) -> Pixels {
        match self {
            Self::Across => point.x,
            Self::Down => point.y,
        }
    }

    fn length(self, size: Size<Pixels>) -> Pixels {
        match self {
            Self::Across => size.width,
            Self::Down => size.height,
        }
    }

    fn min_length(self) -> Pixels {
        match self {
            Self::Across => MIN_WIDTH,
            Self::Down => MIN_HEIGHT,
        }
    }

    /// The part of `area` from one distance along it to another.
    fn slice(self, area: Bounds<Pixels>, from: Pixels, to: Pixels) -> Bounds<Pixels> {
        let origin = area.origin;
        match self {
            Self::Across => Bounds::new(
                point(origin.x + from, origin.y),
                size(to - from, area.size.height),
            ),
            Self::Down => Bounds::new(
                point(origin.x, origin.y + from),
                size(area.size.width, to - from),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum Node {
    Pane(PaneId),
    Split {
        axis: Axis,
        /// Each with its share of the length. Shares add up to one.
        children: Vec<(Node, f32)>,
    },
}

/// A line that can be dragged.
#[derive(Clone, Debug, PartialEq)]
pub struct Divider {
    pub axis: Axis,
    pub line: Bounds<Pixels>,
    /// Which split it belongs to, as the child to take at each level, and which of its children it
    /// comes after.
    path: Vec<usize>,
    after: usize,
    /// Where the children on either side of it begin and end.
    from: Pixels,
    to: Pixels,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub panes: Vec<(PaneId, Bounds<Pixels>)>,
    pub dividers: Vec<Divider>,
}

impl Layout {
    pub fn bounds(&self, pane: PaneId) -> Option<Bounds<Pixels>> {
        let found = self.panes.iter().find(|(id, _)| *id == pane);
        found.map(|(_, bounds)| *bounds)
    }
}

/// The panes of one tab, of which there is always at least one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Panes {
    root: Node,
    active: PaneId,
}

impl Panes {
    pub fn new(pane: PaneId) -> Self {
        Self {
            root: Node::Pane(pane),
            active: pane,
        }
    }

    /// Every pane there is.
    pub fn ids(&self) -> Vec<PaneId> {
        let mut ids = Vec::new();
        self.root.collect(&mut ids);
        ids
    }

    /// The same panes under other names. One without a new name keeps its own.
    pub fn renamed(mut self, names: &HashMap<PaneId, PaneId>) -> Self {
        self.root.rename(names);
        self.active = names.get(&self.active).copied().unwrap_or(self.active);
        self
    }

    pub fn active(&self) -> PaneId {
        self.active
    }

    /// Makes a pane active, returning whether that changed anything.
    pub fn activate(&mut self, pane: PaneId) -> bool {
        let changes = self.active != pane && self.root.contains(pane);
        if changes {
            self.active = pane;
        }
        changes
    }

    pub fn is_split(&self) -> bool {
        matches!(self.root, Node::Split { .. })
    }

    pub fn layout(&self, area: Bounds<Pixels>) -> Layout {
        let mut layout = Layout::default();
        self.root.lay_out(area, &mut Vec::new(), &mut layout);
        layout
    }

    /// Gives half of the active pane to a new one after it, which becomes active. Returns whether
    /// there was room.
    pub fn split(&mut self, axis: Axis, new: PaneId, area: Bounds<Pixels>) -> bool {
        let Some(bounds) = self.layout(area).bounds(self.active) else {
            return false;
        };
        if (axis.length(bounds.size) - LINE) / 2.0 < axis.min_length() {
            return false;
        }
        self.root.split(self.active, axis, new);
        self.active = new;
        true
    }

    /// Removes a pane and gives its space to a neighbor, which becomes active if it was. Returns
    /// false if it is the only one.
    pub fn close(&mut self, pane: PaneId) -> bool {
        let Some(neighbor) = self.root.remove(pane) else {
            return false;
        };
        if self.active == pane {
            self.active = neighbor;
        }
        true
    }

    /// The pane next to the active one, the one sharing most of its edge if there are several.
    pub fn neighbor(&self, side: Side, area: Bounds<Pixels>) -> Option<PaneId> {
        let layout = self.layout(area);
        let here = layout.bounds(self.active)?;
        let shared = |there: Bounds<Pixels>| {
            let gap = match side {
                Side::Left => here.left() - there.right(),
                Side::Right => there.left() - here.right(),
                Side::Up => here.top() - there.bottom(),
                Side::Down => there.top() - here.bottom(),
            };
            let (from, to) = match side {
                Side::Left | Side::Right => (
                    here.top().max(there.top()),
                    here.bottom().min(there.bottom()),
                ),
                Side::Up | Side::Down => (
                    here.left().max(there.left()),
                    here.right().min(there.right()),
                ),
            };
            (gap == LINE && to > from).then(|| f32::from(to - from))
        };
        let candidates = layout.panes.iter();
        let candidates = candidates.filter_map(|(id, bounds)| Some((*id, shared(*bounds)?)));
        candidates
            // The first of equals, which `max_by` would not give.
            .reduce(|best, next| if next.1 > best.1 { next } else { best })
            .map(|(id, _)| id)
    }

    /// Moves a divider to a position, as far as the panes beside it allow.
    pub fn drag(&mut self, divider: &Divider, position: Point<Pixels>) {
        let Some(Node::Split { axis, children }) = self.root.at(&divider.path) else {
            return;
        };
        let (Some(before), Some(after)) = (
            children.get(divider.after).map(|child| child.1),
            children.get(divider.after + 1).map(|child| child.1),
        ) else {
            return;
        };
        let length = divider.to - divider.from - LINE;
        let least = axis.min_length().min(length / 2.0);
        let wanted = axis.along(position) - divider.from - LINE / 2.0;
        let share = wanted.clamp(least, length - least) / length;
        children[divider.after].1 = (before + after) * share;
        children[divider.after + 1].1 = (before + after) * (1.0 - share);
    }

    /// Makes the panes on either side of a divider, and any beside them, the same size.
    pub fn even_out(&mut self, divider: &Divider) {
        if let Some(Node::Split { children, .. }) = self.root.at(&divider.path) {
            let share = 1.0 / children.len() as f32;
            children.iter_mut().for_each(|child| child.1 = share);
        }
    }
}

impl Node {
    fn collect(&self, ids: &mut Vec<PaneId>) {
        match self {
            Self::Pane(id) => ids.push(*id),
            Self::Split { children, .. } => {
                for (child, _) in children {
                    child.collect(ids);
                }
            }
        }
    }

    fn rename(&mut self, names: &HashMap<PaneId, PaneId>) {
        match self {
            Self::Pane(id) => *id = names.get(id).copied().unwrap_or(*id),
            Self::Split { children, .. } => {
                for (child, _) in children {
                    child.rename(names);
                }
            }
        }
    }

    fn contains(&self, pane: PaneId) -> bool {
        match self {
            Self::Pane(id) => *id == pane,
            Self::Split { children, .. } => children.iter().any(|(child, _)| child.contains(pane)),
        }
    }

    fn at(&mut self, path: &[usize]) -> Option<&mut Self> {
        match (path, self) {
            ([], node) => Some(node),
            ([first, rest @ ..], Self::Split { children, .. }) => {
                children.get_mut(*first)?.0.at(rest)
            }
            _ => None,
        }
    }

    fn first(&self) -> PaneId {
        match self {
            Self::Pane(id) => *id,
            Self::Split { children, .. } => children[0].0.first(),
        }
    }

    fn last(&self) -> PaneId {
        match self {
            Self::Pane(id) => *id,
            Self::Split { children, .. } => children[children.len() - 1].0.last(),
        }
    }

    fn lay_out(&self, area: Bounds<Pixels>, path: &mut Vec<usize>, layout: &mut Layout) {
        let (axis, children) = match self {
            Self::Pane(id) => {
                layout.panes.push((*id, area));
                return;
            }
            Self::Split { axis, children } => (*axis, children),
        };
        let lines = LINE * (children.len() - 1) as f32;
        let length = (axis.length(area.size) - lines).max(px(0.0));
        // Ends are rounded rather than lengths, so whole pixels still add up to the whole.
        let mut shares = 0.0;
        let ends: Vec<_> = children
            .iter()
            .enumerate()
            .map(|(index, (_, share))| {
                shares += share;
                let last = index + 1 == children.len();
                let end = if last {
                    length
                } else {
                    (length * shares).round()
                };
                end + LINE * index as f32
            })
            .collect();
        let start = |index: usize| match index {
            0 => px(0.0),
            _ => ends[index - 1] + LINE,
        };
        for (index, (child, _)) in children.iter().enumerate() {
            let bounds = axis.slice(area, start(index), ends[index]);
            path.push(index);
            child.lay_out(bounds, path, layout);
            path.pop();
            if index + 1 < children.len() {
                let origin = axis.along(area.origin);
                layout.dividers.push(Divider {
                    axis,
                    line: axis.slice(area, ends[index], ends[index] + LINE),
                    path: path.clone(),
                    after: index,
                    from: origin + start(index),
                    to: origin + ends[index + 1],
                });
            }
        }
    }

    fn split(&mut self, pane: PaneId, axis: Axis, new: PaneId) {
        match self {
            Self::Pane(id) if *id == pane => {
                *self = Self::Split {
                    axis,
                    children: vec![(Self::Pane(pane), 0.5), (Self::Pane(new), 0.5)],
                };
            }
            Self::Pane(_) => {}
            Self::Split {
                axis: own,
                children,
            } => {
                let index = children
                    .iter()
                    .position(|(child, _)| *child == Self::Pane(pane));
                if let Some(index) = index.filter(|_| *own == axis) {
                    let half = children[index].1 / 2.0;
                    children[index].1 = half;
                    children.insert(index + 1, (Self::Pane(new), half));
                } else {
                    for (child, _) in children {
                        child.split(pane, axis, new);
                    }
                }
            }
        }
    }

    /// Removes a pane from somewhere below, returning the one that got its space.
    fn remove(&mut self, pane: PaneId) -> Option<PaneId> {
        let Self::Split { axis, children } = self else {
            return None;
        };
        let index = children
            .iter()
            .position(|(child, _)| *child == Self::Pane(pane));
        let neighbor = if let Some(index) = index {
            let (_, share) = children.remove(index);
            let (heir, neighbor) = match index.checked_sub(1) {
                Some(before) => (before, children[before].0.last()),
                None => (0, children[0].0.first()),
            };
            children[heir].1 += share;
            neighbor
        } else {
            children
                .iter_mut()
                .find_map(|(child, _)| child.remove(pane))?
        };

        // A split that is left with one child gives way to it, and one inside another that goes
        // the same way becomes part of it.
        let own = *axis;
        let flattened =
            std::mem::take(children)
                .into_iter()
                .flat_map(|(child, share)| match child {
                    Self::Split { axis, children } if axis == own => children
                        .into_iter()
                        .map(|(child, part)| (child, part * share))
                        .collect(),
                    child => vec![(child, share)],
                });
        *children = flattened.collect();
        if children.len() == 1 {
            *self = children.remove(0).0;
        }
        Some(neighbor)
    }
}

#[cfg(test)]
#[path = "panes_tests.rs"]
mod tests;
