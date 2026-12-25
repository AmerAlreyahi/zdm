//! Brings a row of a long list into view, moving the list as little as possible.
use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, Scrollable};
use iced::advanced::widget::{Id, Operation};
use iced::{Rectangle, Task, Vector};

use crate::tokens::{dim, gap};

struct Reveal {
    list: Id,
    row: usize,
}

/// Where to scroll so that `top..bottom` is seen, or nothing when it already is.
fn offset(top: f32, bottom: f32, seen_from: f32, height: f32) -> Option<f32> {
    if top < seen_from {
        Some(top)
    } else if bottom > seen_from + height {
        Some(bottom - height)
    } else {
        None
    }
}

impl<T> Operation<T> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&self.list) {
            return;
        }
        let top = self.row as f32 * (dim::ROW + gap::HAIR);
        if let Some(y) = offset(top, top + dim::ROW, translation.y, bounds.height) {
            state.scroll_to(AbsoluteOffset { x: None, y: Some(y) });
        }
    }
}

/// Show the row with this number in the list called `list`.
pub fn reveal<M: Send + 'static>(list: &'static str, row: usize) -> Task<M> {
    iced::advanced::widget::operate(Reveal { list: Id::new(list), row })
}

#[cfg(test)]
mod tests {
    use super::offset;

    #[test]
    fn moves_as_little_as_possible() {
        assert_eq!(offset(60.0, 118.0, 0.0, 300.0), None);
        assert_eq!(offset(300.0, 358.0, 0.0, 300.0), Some(58.0));
        assert_eq!(offset(0.0, 58.0, 58.0, 300.0), Some(0.0));
    }
}
