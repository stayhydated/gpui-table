use gpui_kit::component::table::TableState;
use gpui_kit::{AppContext as _, Empty, TestAppContext};

#[derive(Clone, gpui_table::GpuiTable)]
#[gpui_table(filters, row_id = "id")]
struct Record {
    #[gpui_table(skip)]
    id: u64,
    #[gpui_table(filter(gpui_table_component::TextFilterAdapter))]
    name: String,
}

fn rows() -> Vec<Record> {
    vec![
        Record {
            id: 1,
            name: "alpha".into(),
        },
        Record {
            id: 2,
            name: "beta".into(),
        },
    ]
}

#[derive(gpui_table::GpuiTable)]
#[gpui_table(filters)]
struct Event {
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    cx: String,
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    on_filter_change: String,
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    r#type: String,
}

#[gpui_kit::test]
fn filter_fields_can_use_builder_parameter_names_and_raw_identifiers(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| gpui_table_component::i18n::init(cx).unwrap());
    let window = cx.add_window(|_, _| Empty);
    window
        .update(cx, |_, window, cx| {
            let filters = EventFilterEntities::build(None, cx);
            filters.apply_values(
                EventFilterValues {
                    cx: "context".into(),
                    on_filter_change: "event".into(),
                    r#type: "kind".into(),
                },
                window,
                cx,
            );
            assert_eq!(filters.cx_value(cx), "context");
            assert_eq!(filters.on_filter_change_value(cx), "event");
            assert_eq!(filters.type_value(cx), "kind");
            assert_eq!(EventTableColumn::RType.key(), "r#type");
            let columns = <Event as gpui_table::TableRowMeta>::table_columns();
            assert_eq!(columns[2].name.as_ref(), "Type");
            let sidebar = filters.filter_sidebar_data(cx);
            assert_eq!(sidebar.groups()[0].items()[2].label().as_ref(), "Type");
        })
        .unwrap();
}

#[derive(gpui_table::GpuiTable)]
#[gpui_table(filters)]
struct Message {
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    r#type: String,
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    r_type: String,
    #[gpui_table(filter(gpui_table_component::TextFilter))]
    __on_filter_change: String,
}

#[gpui_kit::test]
fn raw_and_private_filter_names_remain_independent(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    assert_eq!(MessageTableColumn::Type.key(), "r#type");
    assert_eq!(MessageTableColumn::RType.key(), "r_type");
    cx.update(gpui_kit::init);
    cx.update(|cx| gpui_table_component::i18n::init(cx).unwrap());
    let changes = Rc::new(Cell::new(0));
    let window = cx.add_window(|_, _| Empty);
    window
        .update(cx, |_, window, cx| {
            let changes = changes.clone();
            let filters = MessageFilterEntities::build(
                Some(Rc::new(move |_, _| changes.set(changes.get() + 1))),
                cx,
            );
            filters.apply_values(
                MessageFilterValues {
                    r#type: "first".into(),
                    r_type: "second".into(),
                    __on_filter_change: "third".into(),
                },
                window,
                cx,
            );
            assert_eq!(filters.type_value(cx), "first");
            assert_eq!(filters.r_type_value(cx), "second");
            assert_eq!(filters.__on_filter_change_value(cx), "third");
        })
        .unwrap();
    cx.run_until_parked();
    assert_eq!(changes.get(), 1);
}

#[gpui_kit::test]
fn attaching_client_filters_keeps_the_selected_record(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;
    use gpui_kit::component::table::TableSelection;
    use gpui_table::runtime::{TableRowSelection, selection};

    cx.update(gpui_kit::init);
    cx.update(|cx| gpui_table_component::i18n::init(cx).unwrap());
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            let mut delegate = RecordTableDelegate::new(rows());
            delegate.set_filter_values(RecordFilterValues {
                name: "beta".into(),
            });
            cx.new(|cx| selection::new_multi_row_table(delegate, window, cx))
        })
        .unwrap();
    let revision = table.update(cx, |table, cx| {
        selection::select_row(table, 0, Modifiers::none(), cx);
        assert_eq!(TableRowSelection::capture(table).row_ids(), [2]);
        selection::selection_revision(table)
    });

    // The new controls start empty, bringing alpha back before beta.
    let _filters = cx.update(|cx| RecordFilterEntities::build_for_table(table.clone(), cx));
    table.read_with(cx, |table, _| {
        assert_eq!(table.selection(), TableSelection::Row(1));
        assert_eq!(TableRowSelection::capture(table).row_ids(), [2]);
        assert_eq!(selection::row_selection_cursor(table), Some(1));
        assert_eq!(selection::row_selection_anchor(table), Some(1));
        assert_eq!(selection::selection_revision(table), revision);
    });
}

#[gpui_kit::test]
fn loader_reloads_reconcile_selection_with_the_remaining_records(cx: &mut TestAppContext) {
    use gpui_kit::Modifiers;
    use gpui_kit::component::table::TableSelection;
    use gpui_table::runtime::{TableRowSelection, selection};
    use std::rc::Rc;

    cx.update(gpui_kit::init);
    cx.update(|cx| gpui_table_component::i18n::init(cx).unwrap());
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| {
                selection::new_multi_row_table(RecordTableDelegate::new(rows()), window, cx)
            })
        })
        .unwrap();
    let select_first = |cx: &mut TestAppContext| {
        table.update(cx, |table, cx| {
            selection::select_row(table, 0, Modifiers::none(), cx);
            selection::selection_revision(table)
        })
    };
    let assert_cleared = |cx: &TestAppContext, revision| {
        table.read_with(cx, |table, _| {
            assert!(table.delegate().rows.is_empty());
            assert_eq!(table.selection(), TableSelection::None);
            assert!(selection::selected_rows(table).is_empty());
            assert_eq!(selection::row_selection_cursor(table), None);
            assert_eq!(selection::row_selection_anchor(table), None);
            assert_eq!(selection::selection_revision(table), revision);
        });
    };

    let revision = select_first(cx);
    let filters = window
        .update(cx, |_, window, cx| {
            RecordFilterEntities::build_for_table_loader(table.clone(), window, cx)
        })
        .unwrap();
    assert_cleared(cx, revision);

    table.update(cx, |table, _| table.delegate_mut().rows = rows());
    let revision = select_first(cx);
    window
        .update(cx, |_, window, cx| {
            filters.apply_values(
                RecordFilterValues {
                    name: "beta".into(),
                },
                window,
                cx,
            );
        })
        .unwrap();
    assert_cleared(cx, revision);

    // A custom reload can retain records in a different order.
    table.update(cx, |table, _| {
        table.delegate_mut().clear_filter_values();
        table.delegate_mut().rows = rows();
    });
    let revision = select_first(cx);
    let custom = window
        .update(cx, |_, window, cx| {
            RecordFilterEntities::build_for_table_loader_with(
                table.clone(),
                Some(Rc::new(|delegate, _, _| delegate.rows.reverse())),
                window,
                cx,
            )
        })
        .unwrap();
    table.read_with(cx, |table, _| {
        assert_eq!(table.selection(), TableSelection::Row(1));
        assert_eq!(TableRowSelection::capture(table).row_ids(), [1]);
        assert_eq!(selection::row_selection_anchor(table), Some(1));
    });
    window
        .update(cx, |_, window, cx| custom.reset_filters(window, cx))
        .unwrap();
    table.read_with(cx, |table, _| {
        assert_eq!(table.selection(), TableSelection::Row(0));
        assert_eq!(TableRowSelection::capture(table).row_ids(), [1]);
        assert_eq!(selection::selection_revision(table), revision);
    });
}

#[gpui_kit::test]
fn generated_filter_builders_release_entities_and_ignore_closed_tables(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    cx.update(|cx| gpui_table_component::i18n::init(cx).unwrap());
    let window = cx.add_window(|_, _| Empty);
    for loader in [false, true] {
        let (table, filters) = window
            .update(cx, |_, window, cx| {
                let table =
                    cx.new(|cx| TableState::new(RecordTableDelegate::new(rows()), window, cx));
                let filters = if loader {
                    RecordFilterEntities::build_for_table_loader(table.clone(), window, cx)
                } else {
                    RecordFilterEntities::build_for_table(table.clone(), cx)
                };
                filters.apply_values(
                    RecordFilterValues {
                        name: "alpha".into(),
                    },
                    window,
                    cx,
                );
                (table, filters)
            })
            .unwrap();
        cx.update(|cx| {
            assert_eq!(
                table.read(cx).delegate().visible_row_indices().len(),
                if loader { 0 } else { 1 }
            )
        });
        if !loader {
            use gpui_kit::component::table::TableSelection;
            table.update(cx, |table, cx| table.set_selected_row(0, cx));
            window
                .update(cx, |_, window, cx| filters.reset_filters(window, cx))
                .unwrap();
            assert_eq!(
                table.read_with(cx, |table, _| table.selection()),
                TableSelection::Row(0)
            );
            window
                .update(cx, |_, window, cx| {
                    filters.apply_values(
                        RecordFilterValues {
                            name: "beta".into(),
                        },
                        window,
                        cx,
                    );
                })
                .unwrap();
            assert_eq!(
                table.read_with(cx, |table, _| table.selection()),
                TableSelection::None
            );
        }
        let table_weak = table.downgrade();
        let filter_weak = filters.name.downgrade();
        drop(table);
        cx.update(|_| {});
        assert!(table_weak.upgrade().is_none());
        // A queued control callback may run after its target table closes.
        window
            .update(cx, |_, window, cx| filters.reset_filters(window, cx))
            .unwrap();
        drop(filters);
        cx.update(|_| {});
        assert!(filter_weak.upgrade().is_none());
    }
}
