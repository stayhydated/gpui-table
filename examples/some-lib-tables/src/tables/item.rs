use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::component::v_flex;
use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window,
};
use some_lib::structs::item::*;
#[gpui_storybook::story]
#[derive(gpui_storybook::StoryControls)]
pub struct ItemTableStory {
    table: Entity<TableState<ItemTableDelegate>>,
    _subscription: Subscription,
}
impl gpui_storybook::Story for ItemTableStory {
    fn title(cx: &gpui_kit::App) -> String {
        gpui_table_component::i18n::localize_label::<Item>(cx)
    }
    fn new_view(window: &mut Window, cx: &mut App) -> Entity<Self> {
        Self::view(window, cx)
    }
}
impl Focusable for ItemTableStory {
    fn focus_handle(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.table.focus_handle(cx)
    }
}
impl ItemTableStory {
    pub fn view(window: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| Self::new(window, cx))
    }
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let delegate = ItemTableDelegate::new(vec![]);
        let table = cx.new(|cx| TableState::new(delegate, window, cx));
        table.update(cx, |table, cx| {
            use gpui_table::runtime::TableDataLoader as _;
            table.delegate_mut().load_data(window, cx);
        });
        let _subscription = cx.observe(&table, |_, _, cx| cx.notify());
        Self {
            table,
            _subscription,
        }
    }
}
impl Render for ItemTableStory {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let table = self.table.read(cx);
        let delegate = table.delegate();
        v_flex()
            .size_full()
            .gap_4()
            .p_4()
            .child(gpui_table_component::TableStatusBar::new(
                delegate.rows.len(),
                delegate.loading,
                delegate.eof,
            ))
            .child(
                gpui_kit::div()
                    .w_full()
                    .h(gpui_kit::px(240.))
                    .flex_grow_1()
                    .child(
                        DataTable::new(&self.table)
                            .stripe(true)
                            .scrollbar_visible(true, true),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_storybook::StoryContainer;
    use std::time::Duration;

    #[gpui_kit::test]
    fn storybook_shows_loaded_rows_in_the_canvas(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(|cx| some_lib::i18n::apply_locale(Default::default(), cx).unwrap());
        let mut table = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let story = ItemTableStory::view(window, cx);
            table = Some(story.read(cx).table.clone());
            StoryContainer::new(window, cx).story(story.into(), "ItemTableStory")
        });
        let table = table.unwrap();
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(101));
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.render_frame(cx);
            let delegate = table.read(cx).delegate();
            assert!(!delegate.rows.is_empty());
            assert!(!delegate.visible_rows.is_empty());
        });
    }
}
