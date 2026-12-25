//! Which rows are chosen, the way file managers do it.
use std::collections::BTreeSet;

use zdm_protocol::Id;

/// What a click on a row means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Only this one.
    Only,
    /// This one too, or no longer (Ctrl, Command on a Mac).
    Toggle,
    /// Everything up to here (Shift).
    Range,
}

#[derive(Debug, Default, Clone)]
pub struct Chosen {
    ids: BTreeSet<Id>,
    /// Where a choice with Shift begins.
    anchor: Option<Id>,
}

impl Chosen {
    pub fn has(&self, id: Id) -> bool {
        self.ids.contains(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.ids.iter().copied()
    }

    pub fn only(&mut self, id: Id) {
        self.ids = BTreeSet::from([id]);
        self.anchor = Some(id);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Add one, or take it out again.
    pub fn toggle(&mut self, id: Id) {
        if !self.ids.remove(&id) {
            self.ids.insert(id);
        }
        self.anchor = Some(id);
    }

    /// `shown` are the rows as they stand in the list.
    pub fn press(&mut self, id: Id, how: How, shown: &[Id]) {
        let place = |id: Id| shown.iter().position(|&s| s == id);
        match how {
            How::Only => self.only(id),
            How::Toggle => self.toggle(id),
            How::Range => match (self.anchor.and_then(place), place(id)) {
                (Some(a), Some(b)) => self.ids = shown[a.min(b)..=a.max(b)].iter().copied().collect(),
                _ => self.only(id),
            },
        }
    }

    pub fn all(&mut self, shown: &[Id]) {
        self.ids = shown.iter().copied().collect();
    }

    /// A right click on a row outside of the choice chooses that row.
    pub fn menu(&mut self, id: Id) {
        if !self.has(id) {
            self.only(id);
        }
    }

    /// One row up or down with the arrow keys.
    pub fn step(&mut self, down: bool, shown: &[Id]) {
        let here = self.anchor.and_then(|a| shown.iter().position(|&s| s == a));
        let next = match (here, down) {
            (Some(i), true) => (i + 1).min(shown.len().saturating_sub(1)),
            (Some(i), false) => i.saturating_sub(1),
            (None, true) => 0,
            (None, false) => shown.len().saturating_sub(1),
        };
        if let Some(&id) = shown.get(next) {
            self.only(id);
        }
    }

    /// Forget rows that are no longer shown, so that nothing unseen is paused or removed.
    pub fn keep(&mut self, shown: &[Id]) {
        self.ids.retain(|id| shown.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(c: &Chosen) -> Vec<u64> {
        c.ids().map(|id| id.0).collect()
    }

    #[test]
    fn click_ctrl_and_shift() {
        // The order in the list is not the order of the numbers.
        let shown = [5, 3, 9, 1, 7].map(Id);
        let mut c = Chosen::default();
        c.press(Id(3), How::Only, &shown);
        c.press(Id(1), How::Range, &shown);
        assert_eq!(chosen(&c), [1, 3, 9]);
        c.press(Id(5), How::Range, &shown);
        assert_eq!(chosen(&c), [3, 5], "from the first click, the other way");
        c.press(Id(7), How::Toggle, &shown);
        c.press(Id(3), How::Toggle, &shown);
        assert_eq!(chosen(&c), [5, 7]);
        c.press(Id(9), How::Only, &shown);
        assert_eq!(chosen(&c), [9]);
    }

    #[test]
    fn menu_all_and_rows_that_are_gone() {
        let shown = [1, 2, 3].map(Id);
        let mut c = Chosen::default();
        c.all(&shown);
        c.menu(Id(2));
        assert_eq!(c.ids().count(), 3, "a right click inside keeps the choice");
        c.keep(&[Id(2)]);
        assert_eq!(chosen(&c), [2]);
        c.menu(Id(3));
        assert_eq!(chosen(&c), [3]);
        c.press(Id(1), How::Range, &[Id(1)]);
        assert_eq!(chosen(&c), [1], "the start of the range is gone");
    }

    #[test]
    fn arrow_keys_stop_at_the_ends() {
        let shown = [1, 2].map(Id);
        let mut c = Chosen::default();
        c.step(true, &shown);
        assert_eq!(chosen(&c), [1]);
        c.step(true, &shown);
        c.step(true, &shown);
        assert_eq!(chosen(&c), [2]);
        c.step(false, &[]);
        assert_eq!(chosen(&c), [2]);
    }
}
