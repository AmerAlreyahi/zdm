//! A theme as a small picture of the window.
use iced::widget::{Space, column, container, row};
use iced::{Alignment, Border, Color, Element, Length};

use crate::glow::{Glow, Look};
use crate::icons::{Icon, icon};
use crate::themes::Theme;
use crate::tokens::{Tokens, dim, gap, inside};
use crate::ui::{Kind, Ui, quad};

fn bar<'a, M: 'a>(width: f32, height: f32, color: Color) -> Element<'a, M> {
    container(Space::new().width(width).height(height))
        .style(move |_| container::background(color).border(Border::default().rounded(height / 2.0)))
        .into()
}

/// The sidebar and two downloads, in the colours of `t`.
fn picture<'a, M: 'a>(t: Tokens, corner: f32) -> Element<'a, M> {
    const SIZE: (f32, f32) = (78.0, 50.0);
    let grey = t.fg_3.scale_alpha(0.7);
    let side = column![bar(15.0, 5.0, t.accent), bar(12.0, 3.0, grey), bar(15.0, 3.0, grey)];
    let sheet = column![bar(21.0, 4.0, t.fg), bar(34.0, 3.0, t.accent), bar(12.0, 3.0, t.good)];
    let sheet = container(sheet.spacing(6))
        .padding([0, 8])
        .center_y(Length::Fill)
        .width(Length::Fill)
        .style(move |_| quad(t.card, t.line, 5.0));
    container(row![side.spacing(5), sheet].spacing(7).align_y(Alignment::Center))
        .padding(6)
        .width(SIZE.0)
        .height(SIZE.1)
        .style(move |_| quad(t.bg, t.edge, corner))
        .into()
}

impl Ui {
    /// One theme to choose, with its picture, its name and a mark.
    pub fn swatch<'a, M: Clone + 'a>(
        self,
        theme: &'static Theme,
        about: String,
        on: bool,
        press: M,
    ) -> Element<'a, M> {
        const SPACE: f32 = 9.0;
        let t = self.t;
        let words = column![self.text(theme.name, Kind::Control, t.fg), self.cut(about, Kind::Micro, t.fg_3)];
        let mark = on.then(|| icon(Icon::Check, dim::ICON_S, t.accent));
        let face = row![picture(Tokens::from(theme), inside(SPACE)), words.width(Length::Fill)]
            .push(mark)
            .spacing(gap::L)
            .align_y(Alignment::Center);
        let face = container(face).padding([SPACE, SPACE]).width(Length::Fill);
        let look = if on {
            Look { rest: t.soft, line: t.accent, ..Look::quiet(t.soft, [t.fg; 2]) }
        } else {
            Look { rest: t.card, line: t.line, ..Look::quiet(t.hover, [t.fg; 2]) }
        };
        self.pressable(Glow::new(face, look, Some(press.clone())), Some(press))
    }
}
