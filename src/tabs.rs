//! Which tabs are open and which one is showing.

/// An ordered list with one active item whenever it isn't empty.
#[derive(Debug)]
pub struct TabList<T> {
    items: Vec<T>,
    active: usize,
}

impl<T> Default for TabList<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            active: 0,
        }
    }
}

impl<T> TabList<T> {
    /// Adds a tab at the end and shows it.
    pub fn open(&mut self, item: T) {
        self.items.push(item);
        self.active = self.items.len() - 1;
    }

    /// Closes a tab. If it was showing, the tab that takes its place shows, or the one before it
    /// if it was last.
    pub fn close(&mut self, index: usize) -> Option<T> {
        if index >= self.items.len() {
            return None;
        }
        let item = self.items.remove(index);
        if index < self.active {
            self.active -= 1;
        }
        self.active = self.active.min(self.items.len().saturating_sub(1));
        Some(item)
    }

    /// Shows a tab, returning whether it exists.
    pub fn select(&mut self, index: usize) -> bool {
        let exists = index < self.items.len();
        if exists {
            self.active = index;
        }
        exists
    }

    pub fn select_next(&mut self) {
        if !self.items.is_empty() {
            self.active = (self.active + 1) % self.items.len();
        }
    }

    pub fn select_previous(&mut self) {
        if !self.items.is_empty() {
            self.active = (self.active + self.items.len() - 1) % self.items.len();
        }
    }

    pub fn select_last(&mut self) {
        self.active = self.items.len().saturating_sub(1);
    }

    /// Moves a tab to another position. The same tab stays showing.
    pub fn reorder(&mut self, from: usize, to: usize) {
        if from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.active = if self.active == from {
            to
        } else if from < self.active && self.active <= to {
            self.active - 1
        } else if to <= self.active && self.active < from {
            self.active + 1
        } else {
            self.active
        };
    }

    pub fn active(&self) -> Option<&T> {
        self.items.get(self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut T> {
        self.items.get_mut(self.active)
    }

    pub fn active_index(&self) -> usize {
        self.active
    }

    pub fn position(&self, matches: impl FnMut(&T) -> bool) -> Option<usize> {
        self.items.iter().position(matches)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.items.iter_mut()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tabs(names: &str, active: usize) -> TabList<char> {
        let mut tabs = TabList::default();
        names.chars().for_each(|name| tabs.open(name));
        assert!(tabs.select(active));
        tabs
    }

    #[test]
    fn a_new_tab_is_added_last_and_shown() {
        let mut tabs = tabs("abc", 0);
        tabs.open('d');
        assert_eq!(tabs.iter().collect::<String>(), "abcd");
        assert_eq!(tabs.active(), Some(&'d'));
    }

    #[test]
    fn closing_keeps_or_moves_the_active_tab() {
        for (active, close, expected) in [
            (1, 0, 'b'),
            (1, 2, 'b'),
            (1, 1, 'c'),
            (0, 0, 'b'),
            (2, 2, 'b'),
        ] {
            let mut tabs = tabs("abc", active);
            assert!(tabs.close(close).is_some());
            assert_eq!(tabs.active(), Some(&expected), "{active} {close}");
        }
    }

    #[test]
    fn closing_the_last_tab_leaves_none() {
        let mut tabs = tabs("a", 0);
        assert_eq!(tabs.close(0), Some('a'));
        assert!(tabs.is_empty());
        assert_eq!(tabs.active(), None);
        assert_eq!(tabs.close(0), None);
    }

    #[test]
    fn next_and_previous_wrap() {
        let mut tabs = tabs("abc", 2);
        tabs.select_next();
        assert_eq!(tabs.active_index(), 0);
        tabs.select_previous();
        assert_eq!(tabs.active_index(), 2);
    }

    #[test]
    fn an_empty_list_can_be_navigated() {
        let mut tabs = TabList::<char>::default();
        tabs.select_next();
        tabs.select_previous();
        tabs.select_last();
        assert_eq!(tabs.active(), None);
        assert_eq!(tabs.len(), 0);
    }

    #[test]
    fn reordering_moves_one_tab_and_keeps_the_active_one() {
        for from in 0..4 {
            for to in 0..4 {
                for active in 0..4 {
                    let mut tabs = tabs("abcd", active);
                    let showing = *tabs.active().unwrap();
                    let mut expected: Vec<char> = "abcd".chars().collect();
                    let moved = expected.remove(from);
                    expected.insert(to, moved);

                    tabs.reorder(from, to);
                    assert!(tabs.iter().eq(&expected), "{from} {to}");
                    assert_eq!(tabs.active(), Some(&showing), "{from} {to} {active}");
                }
            }
        }
    }

    #[test]
    fn reordering_past_the_end_changes_nothing() {
        let mut tabs = tabs("abc", 1);
        tabs.reorder(0, 3);
        tabs.reorder(3, 0);
        assert_eq!(tabs.iter().collect::<String>(), "abc");
    }

    #[test]
    fn selecting_a_missing_tab_changes_nothing() {
        let mut tabs = tabs("abc", 1);
        assert!(!tabs.select(3));
        assert_eq!(tabs.active_index(), 1);
        tabs.select_last();
        assert_eq!(tabs.active_index(), 2);
        assert_eq!(tabs.position(|tab| *tab == 'b'), Some(1));
    }
}
