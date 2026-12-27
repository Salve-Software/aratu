//! The bar at the top of a screen and the tabs at the bottom.

mod title;

use std::rc::Rc;

use aratu_ui::{
    Element, Icon, Ignorable, Insets, IntoProp, IntoText, Phrase, Role, Signal, Weight, column,
    go_back, has_way_back, icon, provide_safe_area, row, safe_area, show, system_bars, tabs, text,
    text_scale,
};

use crate::button::icon_button;
use crate::lists::separator;
use crate::theme;
use title::BarParts;

const BACK: Icon = Icon::new(if cfg!(target_os = "android") {
    include_str!("../icons/arrow-back.svg")
} else {
    include_str!("../icons/back.svg")
});
const BAR_HEIGHT: f32 = 52.0;
const TAB_BAR_PADDING: f32 = 19.0;
const TAB_CONTENT: f32 = 37.0;

enum Back {
    IfThereIsAWay,
    By(Box<dyn FnMut()>),
    Never,
}

impl Back {
    fn button(self) -> Element {
        let label = || Phrase::Back.text();
        match self {
            Self::IfThereIsAWay => show(has_way_back(), move || icon_button(BACK, label, go_back)),
            Self::By(handler) => icon_button(BACK, label, handler),
            Self::Never => row(),
        }
    }
}

/// A bar that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct NavBar {
    title: Element,
    back: Back,
    actions: Vec<Element>,
}

/// The bar at the top of a screen, under the status bar. On a screen that a `stack` has over another
/// one, it has a button to go back.
#[track_caller]
pub fn nav_bar<Kind>(title: impl IntoText<Kind>) -> NavBar {
    NavBar {
        title: text(title),
        back: Back::IfThereIsAWay,
        actions: Vec::new(),
    }
}

impl NavBar {
    /// Shows a button to go back, which does this and not what the system does to go back.
    pub fn on_back<R: Ignorable>(mut self, mut handler: impl FnMut() -> R + 'static) -> Self {
        self.back = Back::By(Box::new(move || {
            handler();
        }));
        self
    }

    /// Leaves out the button to go back.
    pub fn without_back(mut self) -> Self {
        self.back = Back::Never;
        self
    }

    /// Adds an icon to tap at the end of the bar, as an `icon_button`.
    pub fn action<IconKind, LabelKind, R: Ignorable>(
        self,
        icon: impl IntoProp<Icon, IconKind>,
        label: impl IntoText<LabelKind>,
        on_tap: impl FnMut() -> R + 'static,
    ) -> Self {
        self.trailing(icon_button(icon, label, on_tap))
    }

    /// Adds an element at the end of the bar, such as an `icon_button` with a `badge` on it.
    pub fn trailing(mut self, element: impl Into<Element>) -> Self {
        self.actions.push(element.into());
        self
    }
}

impl From<NavBar> for Element {
    #[track_caller]
    fn from(bar: NavBar) -> Self {
        let title = bar
            .title
            .font_size(17.0)
            .weight(Weight::SEMIBOLD)
            .color(theme::text)
            .max_lines(1)
            .min_width(0.0)
            .accessibility_role(Role::Header);
        let content = row()
            .height(BAR_HEIGHT)
            .arrange(Rc::new(BarParts))
            .child(title)
            .child(row().child(bar.back.button()))
            .children(bar.actions);
        column()
            .shrink(0.0)
            .background(theme::background)
            .padding_edges(|| Insets {
                bottom: 0.0,
                ..safe_area()
            })
            .child(content)
    }
}

struct Tab {
    icon: Icon,
    label: String,
    screen: Box<dyn Fn() -> Element>,
}

/// Tabs that are being described. They become an element when they are given to a parent.
#[must_use]
pub struct TabView {
    selected: Signal<usize>,
    tabs: Vec<Tab>,
}

/// Screens with a bar at the bottom to go from one to another. Each keeps its state.
pub fn tab_view(selected: Signal<usize>) -> TabView {
    TabView {
        selected,
        tabs: Vec::new(),
    }
}

impl TabView {
    pub fn tab(
        mut self,
        icon: Icon,
        label: impl Into<String>,
        screen: impl Fn() -> Element + 'static,
    ) -> Self {
        self.tabs.push(Tab {
            icon,
            label: label.into(),
            screen: Box::new(screen),
        });
        self
    }
}

impl From<TabView> for Element {
    #[track_caller]
    fn from(view: TabView) -> Self {
        let selected = view.selected;
        let entries = view.tabs.iter().enumerate();
        let buttons = entries.map(|(index, tab)| tab_button(selected, index, tab));
        let bar = row()
            .height(tab_bar_height)
            .children(buttons.collect::<Vec<_>>());
        let bar = column()
            .shrink(0.0)
            .background(theme::surface)
            .padding_edges(|| Insets {
                top: 0.0,
                ..system_bars()
            })
            .child(separator())
            .child(bar);

        let count = view.tabs.len();
        let all = Rc::new(view.tabs);
        let screens = tabs(selected, count, move |index| {
            provide_safe_area(area_over_bar);
            (all[index].screen)()
        });
        column()
            .fill()
            .background(theme::background)
            .child(row().flex(1.0).child(screens))
            .child(bar)
    }
}

// The icon and the name of a tab grow with the texts of the user.
pub(crate) fn tab_bar_height() -> f32 {
    TAB_BAR_PADDING + TAB_CONTENT * text_scale()
}

fn area_over_bar() -> Insets {
    let area = aratu_ui::window_safe_area();
    let bar = tab_bar_height() + system_bars().bottom;
    Insets {
        bottom: (area.bottom - bar).max(0.0),
        ..area
    }
}

fn tab_button(selected: Signal<usize>, index: usize, tab: &Tab) -> Element {
    let color = move || {
        let colors = theme::colors();
        if selected.get() == index {
            colors.accent
        } else {
            colors.muted_text
        }
    };
    let name = text(tab.label.clone())
        .font_size(11.0)
        .weight(Weight::SEMIBOLD)
        .color(color)
        .max_lines(1);
    column()
        .flex(1.0)
        .center()
        .gap(3.0)
        .on_tap(move || selected.set(index))
        .accessibility_label(tab.label.clone())
        .accessibility_role(Role::Button)
        .accessibility_selected(move || selected.get() == index)
        .child(icon(tab.icon).font_size(24.0).color(color))
        .child(name)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, signal};

    use super::*;

    const NO_ICON: Icon = Icon::new("");

    #[test]
    fn a_long_title_stays_between_the_buttons() {
        let titles = [
            "The harbors of the islands in the north of the bay",
            &"o".repeat(80),
        ];
        for title in titles {
            let bar = nav_bar(title).on_back(|| {});
            let bar = bar.action(NO_ICON, "Share", || {});
            let bar = bar.action(NO_ICON, "Edit", || {});
            let app = Headless::new(320.0, 600.0, 1.0, move || column().child(bar));
            let [x, _, width, _] = app.find(title).expect("the title").frame;
            assert!(x >= 48.0 && x + width <= 220.0, "{title}: {x}, {width}");
        }
    }

    #[test]
    fn the_bar_changes_the_visible_tab() {
        let selected = signal(0);
        let mut app = Headless::new(400.0, 800.0, 1.0, move || {
            tab_view(selected)
                .tab(NO_ICON, "Home", || text("The home"))
                .tab(NO_ICON, "Search", || text("The search"))
                .into()
        });
        assert_eq!(app.read(), ["The home", "Home", "Search"]);
        app.tap("Search");
        app.settle();
        assert_eq!(app.read(), ["The search", "Home", "Search"]);
        let [_, y, _, height] = app.find("Home").expect("a tab").frame;
        assert_eq!(y + height, 800.0, "the bar is at the bottom");
    }

    #[test]
    fn the_title_stays_in_the_middle() {
        let app = Headless::new(400.0, 800.0, 1.0, || {
            let bar = nav_bar("Notes").on_back(|| {});
            column()
                .fill()
                .child(bar.action(NO_ICON, "New note", || {}))
        });
        let [x, _, width, _] = app.find("Notes").expect("the title").frame;
        assert!((x + width / 2.0 - 200.0).abs() <= 1.0);
        assert_eq!(app.read(), ["Notes", "Back", "New note"]);
    }
}
