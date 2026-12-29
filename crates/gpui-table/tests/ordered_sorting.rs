use gpui_table::{
    GpuiTable,
    sort::{NullPlacement, SortClause, SortDirection, SortError, SortOrder},
};

#[derive(Clone, GpuiTable)]
#[gpui_table(filters, row_id = "id")]
struct Record {
    #[gpui_table(skip)]
    id: u64,
    #[gpui_table(
        sortable,
        col = "category_key",
        filter(gpui_table_component::TextFilterAdapter)
    )]
    category: String,
    #[gpui_table(sortable, sort_key = calculated_score, style = score_cell)]
    score: i64,
    #[gpui_table(skip)]
    adjustment: i64,
    #[gpui_table(sortable)]
    optional: Option<i64>,
    label: String,
}

fn calculated_score(row: &Record) -> Result<Option<i64>, SortError> {
    row.score
        .checked_add(row.adjustment)
        .map(Some)
        .ok_or_else(|| SortError::Calculation {
            column: "score".into(),
            message: "overflow".into(),
        })
}
fn records() -> Vec<Record> {
    vec![
        Record {
            id: 3,
            category: "a".into(),
            score: 4,
            adjustment: 0,
            optional: None,
            label: "third".into(),
        },
        Record {
            id: 2,
            category: "b".into(),
            score: 1,
            adjustment: 10,
            optional: Some(2),
            label: "second".into(),
        },
        Record {
            id: 1,
            category: "a".into(),
            score: 3,
            adjustment: 1,
            optional: Some(1),
            label: "first".into(),
        },
    ]
}
fn order() -> SortOrder {
    SortOrder::new(vec![
        SortClause::new("category_key", SortDirection::Ascending),
        SortClause::new("score", SortDirection::Descending),
    ])
    .unwrap()
}
fn visible_ids(delegate: &RecordTableDelegate) -> Vec<u64> {
    delegate
        .visible_row_indices()
        .iter()
        .map(|ix| delegate.rows[*ix].id)
        .collect()
}

#[test]
fn generated_ordering_uses_column_keys_calculated_values_and_identity_ties() {
    assert_eq!(RecordTableColumn::Category.key(), "category_key");
    let mut delegate = RecordTableDelegate::new(records());
    delegate.set_ordering(order()).unwrap();
    assert_eq!(visible_ids(&delegate), [1, 3, 2]);
    assert_eq!(
        delegate.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
        [3, 2, 1]
    );
    delegate.rows[0].adjustment = 10;
    delegate.refresh_filtered_rows();
    assert_eq!(visible_ids(&delegate), [3, 1, 2]);
    delegate.set_row_scope(|row| row.id != 3);
    assert_eq!(visible_ids(&delegate), [1, 2]);
    delegate.clear_row_scope();
    delegate.set_ordering(SortOrder::default()).unwrap();
    assert_eq!(visible_ids(&delegate), [3, 2, 1]);
}

#[test]
fn calculated_errors_and_unsupported_columns_are_explicit_and_atomic() {
    let mut delegate = RecordTableDelegate::new(records());
    delegate.set_ordering(order()).unwrap();
    let unsupported =
        SortOrder::new(vec![SortClause::new("label", SortDirection::Ascending)]).unwrap();
    assert_eq!(
        delegate.set_ordering(unsupported),
        Err(SortError::UnsupportedColumn("label".into()))
    );
    assert_eq!(visible_ids(&delegate), [1, 3, 2]);
    delegate.rows[0].score = i64::MAX;
    delegate.rows[0].adjustment = 1;
    delegate.refresh_filtered_rows();
    assert!(matches!(
        delegate.sort_error(),
        Some(SortError::Calculation { .. })
    ));
    delegate.set_row_scope(|row| row.id != 3);
    assert_eq!(delegate.sort_error(), None);
    assert_eq!(visible_ids(&delegate), [1, 2]);
}

#[test]
fn ordering_validates_the_same_scope_it_installs() {
    use std::{cell::Cell, rc::Rc};

    let mut delegate = RecordTableDelegate::new(records());
    delegate.rows[0].score = i64::MAX;
    delegate.rows[0].adjustment = 1;
    let include_first = Rc::new(Cell::new(false));
    let scope = include_first.clone();
    delegate.set_row_scope(move |row| row.id != 3 || scope.get());
    assert_eq!(visible_ids(&delegate), [2, 1]);

    include_first.set(true);
    assert!(matches!(
        delegate.set_ordering(order()),
        Err(SortError::Calculation { .. })
    ));
    assert!(delegate.ordering().is_empty());
    assert_eq!(visible_ids(&delegate), [2, 1]);
}

#[test]
fn order_and_context_updates_each_scan_the_scope_once() {
    use std::{cell::Cell, rc::Rc};

    let mut delegate = RecordTableDelegate::new(records());
    let calls = Rc::new(Cell::new(0));
    let counter = calls.clone();
    delegate.set_row_scope(move |_| {
        counter.set(counter.get() + 1);
        true
    });
    delegate.set_ordering(order()).unwrap();
    assert_eq!(visible_ids(&delegate), [1, 3, 2]);
    assert_eq!(calls.replace(0), delegate.rows.len());
    delegate.set_filter_values(RecordFilterValues {
        category: "a".into(),
    });
    delegate
        .set_resolved_sort_columns(resolved_columns(1))
        .unwrap();
    assert_eq!(visible_ids(&delegate), [1, 3]);
    assert_eq!(calls.get(), delegate.rows.len());
}

#[test]
fn null_policy_and_persistence_round_trip() {
    let order = SortOrder::new(vec![
        SortClause::new("optional", SortDirection::Descending).with_nulls(NullPlacement::First),
    ])
    .unwrap();
    let json = serde_json::to_value(&order).unwrap();
    let restored: SortOrder = serde_json::from_value(json).unwrap();
    assert_eq!(restored, order);
    let mut delegate = RecordTableDelegate::new(records());
    delegate.set_ordering(restored).unwrap();
    assert_eq!(visible_ids(&delegate), [3, 2, 1]);
    for invalid in [
        serde_json::json!([{"column":"optional", "direction":"ascending", "extra":true}]),
        serde_json::json!([{"column":"optional", "direction":"sideways"}]),
        serde_json::json!([{"column":"optional", "direction":"ascending"}, {"column":"optional", "direction":"descending"}]),
    ] {
        assert!(serde_json::from_value::<SortOrder>(invalid).is_err());
    }
}

#[gpui_kit::test]
fn controlled_sort_and_refresh_keep_row_and_cell_selection_on_stable_ids(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::table::{TableSelection, TableState};
    use gpui_kit::{AppContext as _, Empty};
    use gpui_table::runtime::{TableRowSelection, set_table_ordering};
    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| TableState::new(RecordTableDelegate::new(records()), window, cx))
        })
        .unwrap();
    table.update(cx, |table, cx| {
        table.set_selected_row(0, cx);
        set_table_ordering(table, order(), cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(1));
        table.set_selected_cell(2, 1, cx);
        let selection = TableRowSelection::capture(table);
        table.delegate_mut().rows.insert(
            0,
            Record {
                id: 0,
                category: "a".into(),
                score: 20,
                adjustment: 0,
                optional: None,
                label: "inserted".into(),
            },
        );
        table.delegate().refresh_filtered_rows();
        selection.restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Cell(3, 1));
        let selection = TableRowSelection::capture(table);
        assert_eq!(selection.row_id(), Some(&2));
        table.delegate_mut().rows.retain(|row| row.id != 2);
        table.delegate().refresh_filtered_rows();
        selection.clone().restore(table, cx);
        assert_eq!(table.selection(), TableSelection::None);
        table
            .delegate_mut()
            .rows
            .extend(records().into_iter().filter(|row| row.id == 2));
        table.delegate().refresh_filtered_rows();
        selection.restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Cell(3, 1));
    });
}

#[cfg(feature = "inventory")]
#[test]
fn registered_metadata_preserves_source_names_and_exposes_calculated_column_keys() {
    let shape = gpui_table::schema::registry::inventory::iter::<
        gpui_table::schema::registry::GpuiTableShape,
    >
        .into_iter()
        .find(|shape| shape.struct_name == "Record")
        .unwrap();
    assert_eq!(shape.columns[0].field_name, "category");
    assert_eq!(shape.columns[0].key, "category_key");
    assert!(!shape.columns[0].calculated);
    assert!(shape.columns[1].calculated);
}

fn score_cell(
    row: &Record,
    _: &i64,
    _: &mut gpui_kit::Window,
    _: &mut gpui_kit::App,
) -> gpui_kit::AnyElement {
    use gpui_kit::test::TestSupportExt as _;
    use gpui_kit::{
        InteractiveElement as _, IntoElement as _, ParentElement as _,
        StatefulInteractiveElement as _,
    };
    let label = calculated_score(row)
        .ok()
        .flatten()
        .map_or_else(|| "Unavailable".into(), |value| value.to_string());
    gpui_kit::div()
        .id(format!("calculated-score-{}", row.id))
        .test_support()
        .aria_label(label.clone())
        .child(label)
        .into_any_element()
}

#[gpui_kit::test]
fn calculated_cell_presentation_uses_the_same_key_and_refreshes(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::{Root, v_flex};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, px,
        size,
    };
    use gpui_table::runtime::TableRowStyle as _;
    struct Preview(Vec<Record>);
    impl Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            v_flex().size_full().children(
                self.0
                    .iter()
                    .map(|row| row.render_table_cell(RecordTableColumn::Score, window, cx)),
            )
        }
    }
    cx.update(gpui_kit::init);
    let mut preview = None;
    let window = cx.open_window(size(px(640.), px(480.)), |window, cx| {
        let view = cx.new(|_| Preview(records()));
        preview = Some(view.clone());
        Root::new(view, window, cx)
    });
    let preview = preview.unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("calculated-score-1").label(), Some("4"));
        preview.update(cx, |preview, cx| {
            preview.0[2].adjustment = 40;
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(window.find("calculated-score-1").label(), Some("43"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn declared_ordering_capabilities_constrain_headers_and_direct_changes_atomically(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::table::TableDelegate as _;
    cx.update(|cx| {
        let mut delegate = RecordTableDelegate::new(records());
        assert!(delegate.column(1, cx).sort.is_some());
        delegate
            .set_allowed_sort_columns(["category_key", "optional"])
            .unwrap();
        assert!(delegate.column(0, cx).sort.is_some());
        assert!(delegate.column(1, cx).sort.is_none());
        assert_eq!(
            delegate.set_ordering(order()),
            Err(SortError::UnsupportedColumn("score".into()))
        );
        assert!(delegate.ordering().is_empty());
        assert_eq!(
            delegate.set_allowed_sort_columns(["label"]),
            Err(SortError::UnsupportedColumn("label".into()))
        );
        assert!(delegate.column(1, cx).sort.is_none());
        assert_eq!(
            delegate.set_allowed_sort_columns(["optional", "optional"]),
            Err(SortError::DuplicateColumn("optional".into()))
        );
        delegate
            .set_ordering(
                SortOrder::new(vec![SortClause::new("optional", SortDirection::Descending)])
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            delegate.set_allowed_sort_columns(["category_key"]),
            Err(SortError::UnsupportedColumn("optional".into()))
        );
        assert!(delegate.column(2, cx).sort.is_some());
        delegate.set_ordering(SortOrder::default()).unwrap();
        delegate
            .set_allowed_sort_columns(std::iter::empty::<String>())
            .unwrap();
        assert!(delegate.column(0, cx).sort.is_none());
        assert!(delegate.column(2, cx).sort.is_none());
    });
}

fn resolved_columns(factor: i64) -> gpui_table::sort::ResolvedSortColumns<Record> {
    use gpui_table::sort::{ResolvedSortColumn, ResolvedSortColumns};
    ResolvedSortColumns::new([
        ResolvedSortColumn::new("resolved_score", move |row: &Record| {
            row.optional
                .map(|value| {
                    value
                        .checked_mul(factor)
                        .and_then(|value| value.checked_add(row.adjustment))
                        .ok_or_else(|| SortError::Calculation {
                            column: "resolved_score".into(),
                            message: "overflow".into(),
                        })
                })
                .transpose()
        })
        .unwrap(),
    ])
    .unwrap()
}
fn resolved_order() -> SortOrder {
    SortOrder::new(vec![
        SortClause::new("resolved_score", SortDirection::Descending)
            .with_nulls(NullPlacement::First),
    ])
    .unwrap()
}

#[gpui_kit::test]
fn resolved_presentation_and_header_use_the_executable_current_row_key(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::{
        Root,
        table::{Column, ColumnSort, TableDelegate as _, TableState},
        v_flex,
    };
    use gpui_kit::test::{TestSupportExt as _, TestWindowExt as _};
    use gpui_kit::{
        AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
        StatefulInteractiveElement as _, Styled as _, Window, div, px, size,
    };
    use gpui_table::runtime::ResolvedTableColumn;
    struct Preview {
        table: gpui_kit::Entity<TableState<RecordTableDelegate>>,
    }
    impl Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let cells = self.table.update(cx, |table, cx| {
                let native_count = <Record as gpui_table::TableRowMeta>::table_columns().len();
                (0..table.delegate().rows_count(cx))
                    .map(|row| {
                        table
                            .delegate_mut()
                            .render_td(row, native_count, window, cx)
                            .into_any_element()
                    })
                    .collect::<Vec<_>>()
            });
            v_flex().size_full().children(cells)
        }
    }
    cx.update(gpui_kit::init);
    let presentation = || {
        ResolvedTableColumn::new(
            Column::new("resolved_score", "Resolved score").sortable(),
            |row: &Record, _, _| {
                let value = row
                    .optional
                    .map(|value| value * 2 + row.adjustment)
                    .map_or_else(|| "missing".to_owned(), |value| value.to_string());
                div()
                    .id(format!("resolved-current-{}", row.id))
                    .test_support()
                    .aria_label(value.clone())
                    .child(value)
                    .into_any_element()
            },
        )
        .unwrap()
    };
    let mut table_handle = None;
    let mut preview_handle = None;
    let window = cx.open_window(size(px(640.), px(480.)), |window, cx| {
        let mut delegate = RecordTableDelegate::new(records());
        assert_eq!(
            delegate.set_resolved_table_columns(vec![presentation()]),
            Err(SortError::UnsupportedColumn("resolved_score".into()))
        );
        delegate
            .set_resolved_sort_columns(resolved_columns(2))
            .unwrap();
        delegate
            .set_resolved_table_columns(vec![presentation()])
            .unwrap();
        delegate.set_ordering(resolved_order()).unwrap();
        let native_count = <Record as gpui_table::TableRowMeta>::table_columns().len();
        assert_eq!(delegate.columns_count(cx), native_count + 1);
        assert_eq!(
            delegate.column(native_count, cx).name.as_ref(),
            "Resolved score"
        );
        assert_eq!(
            delegate.column(native_count, cx).sort,
            Some(ColumnSort::Descending)
        );
        assert_eq!(
            delegate.set_resolved_table_columns(vec![presentation(), presentation()]),
            Err(SortError::DuplicateColumn("resolved_score".into()))
        );
        let table = cx.new(|cx| TableState::new(delegate, window, cx));
        table_handle = Some(table.clone());
        let preview = cx.new(|_| Preview { table });
        preview_handle = Some(preview.clone());
        Root::new(preview, window, cx)
    });
    let table = table_handle.unwrap();
    let preview = preview_handle.unwrap();
    cx.update_window(window.into(), |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("resolved-current-2").label(), Some("14"));
        assert_eq!(window.find("resolved-current-3").label(), Some("missing"));
        table.update(cx, |table, cx| {
            table.delegate_mut().rows[2].adjustment = 40;
            table.delegate().refresh_filtered_rows();
            cx.notify();
        });
        preview.update(cx, |_, cx| cx.notify());
        window.render_frame(cx);
        assert_eq!(window.find("resolved-current-1").label(), Some("42"));
        assert_eq!(visible_ids(table.read(cx).delegate()), [3, 1, 2]);
        let native_count = <Record as gpui_table::TableRowMeta>::table_columns().len();
        table.update(cx, |table, cx| {
            table
                .delegate_mut()
                .perform_sort(native_count, ColumnSort::Ascending, window, cx)
        });
    })
    .unwrap();
    cx.run_until_parked();
    table.read_with(cx, |table, _| {
        assert_eq!(
            table.delegate().ordering().clauses()[0].column(),
            "resolved_score"
        )
    });
    assert_eq!(
        table.read_with(cx, |table, _| visible_ids(table.delegate())),
        [2, 1, 3]
    );
}

#[test]
fn resolved_columns_execute_typed_context_with_native_keys_nulls_and_stable_identities() {
    let mut delegate = RecordTableDelegate::new(records());
    assert_eq!(
        delegate.set_ordering(resolved_order()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    delegate
        .set_resolved_sort_columns(resolved_columns(2))
        .unwrap();
    delegate
        .set_allowed_sort_columns(["resolved_score", "category_key"])
        .unwrap();
    delegate.set_ordering(resolved_order()).unwrap();
    assert_eq!(visible_ids(&delegate), [3, 2, 1]);
    delegate.rows[2].optional = Some(7);
    delegate.rows[2].adjustment = 0;
    delegate.rows[1].adjustment = 0;
    delegate.refresh_filtered_rows();
    assert_eq!(visible_ids(&delegate), [3, 1, 2]);
    let before = visible_ids(&delegate);
    assert_eq!(
        delegate.set_resolved_sort_columns(Default::default()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    assert_eq!(visible_ids(&delegate), before);
    assert_eq!(
        delegate.resolved_sort_columns().keys().collect::<Vec<_>>(),
        ["resolved_score"]
    );
    delegate.set_ordering(SortOrder::default()).unwrap();
    delegate.set_allowed_sort_columns(["category_key"]).unwrap();
    delegate
        .set_resolved_sort_columns(Default::default())
        .unwrap();
    assert_eq!(
        delegate.set_ordering(resolved_order()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
}

#[test]
fn cached_resolved_keys_are_rebuilt_on_refresh_and_after_errors() {
    use gpui_table::sort::{ResolvedSortColumn, ResolvedSortColumns};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };

    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let column = ResolvedSortColumn::new_cached("resolved_score", move |row: &Record| {
        counter.fetch_add(1, Relaxed);
        calculated_score(row)
    })
    .unwrap();
    let mut delegate = RecordTableDelegate::new(records());
    delegate
        .set_resolved_sort_columns(ResolvedSortColumns::new([column]).unwrap())
        .unwrap();
    delegate.set_ordering(resolved_order()).unwrap();
    assert_eq!(visible_ids(&delegate), [2, 1, 3]);
    assert_eq!(calls.swap(0, Relaxed), 3);

    delegate.rows[2].score = i64::MAX;
    delegate.refresh_filtered_rows();
    assert!(matches!(
        delegate.sort_error(),
        Some(SortError::Calculation { .. })
    ));
    assert_eq!(visible_ids(&delegate), [3, 2, 1]);
    assert_eq!(calls.swap(0, Relaxed), 3);

    delegate.rows[2].score = 16;
    delegate.refresh_filtered_rows();
    assert_eq!(delegate.sort_error(), None);
    assert_eq!(visible_ids(&delegate), [1, 2, 3]);
    assert_eq!(calls.load(Relaxed), 3);
}

#[test]
fn resolved_capabilities_reject_shadowed_duplicate_unknown_and_failed_keys_atomically() {
    use gpui_table::sort::{ResolvedSortColumn, ResolvedSortColumns};
    assert!(
        matches!(ResolvedSortColumns::new([ResolvedSortColumn::new("score", |row: &Record| Ok(Some(row.score))).unwrap()]), Err(SortError::DuplicateColumn(key)) if key == "score")
    );
    assert!(matches!(ResolvedSortColumns::new([
        ResolvedSortColumn::new("extra", |row: &Record| Ok(Some(row.score))).unwrap(),
        ResolvedSortColumn::new("extra", |row: &Record| Ok(Some(row.adjustment))).unwrap(),
    ]), Err(SortError::DuplicateColumn(key)) if key == "extra"));
    assert!(ResolvedSortColumn::<Record>::new(" ", |row| Ok(Some(row.id))).is_err());
    let mut empty = RecordTableDelegate::new(Vec::new());
    assert_eq!(
        empty.set_ordering(resolved_order()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    empty
        .set_resolved_sort_columns(resolved_columns(2))
        .unwrap();
    empty.set_ordering(resolved_order()).unwrap();
    let mut delegate = RecordTableDelegate::new(records());
    delegate
        .set_resolved_sort_columns(resolved_columns(2))
        .unwrap();
    delegate.set_ordering(resolved_order()).unwrap();
    let before = visible_ids(&delegate);
    let failed =
        ResolvedSortColumns::new([ResolvedSortColumn::new("resolved_score", |_row: &Record| {
            Err::<Option<i64>, _>(SortError::Calculation {
                column: "resolved_score".into(),
                message: "unavailable".into(),
            })
        })
        .unwrap()])
        .unwrap();
    assert!(matches!(
        delegate.set_resolved_sort_columns(failed),
        Err(SortError::Calculation { .. })
    ));
    assert_eq!(visible_ids(&delegate), before);
    delegate.rows[1].optional = Some(i64::MAX);
    delegate.refresh_filtered_rows();
    assert!(matches!(
        delegate.sort_error(),
        Some(SortError::Calculation { .. })
    ));
    delegate.set_row_scope(|row| row.id != 2);
    assert_eq!(delegate.sort_error(), None);
    assert_eq!(visible_ids(&delegate), [3, 1]);
}

#[test]
fn resolved_source_keys_preserve_exact_large_values_and_preflight_single_row_errors() {
    use gpui_table::sort::{ResolvedSortColumn, ResolvedSortColumns};
    let mut source = records();
    source[0].optional = Some(9_007_199_254_740_993);
    source[1].optional = Some(9_007_199_254_740_994);
    source[2].optional = Some(9_007_199_254_740_995);
    for row in &mut source {
        row.adjustment = 0;
    }
    let context = resolved_columns(1);
    let order = resolved_order();
    let indices = context.sorted_indices(&order, &source).unwrap();
    assert_eq!(
        indices.iter().map(|ix| source[*ix].id).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    source[1].optional = None;
    assert_eq!(context.sorted_indices(&order, &source).unwrap(), [1, 2, 0]);
    let unordered =
        ResolvedSortColumns::new([ResolvedSortColumn::new("value", |_row: &Record| {
            Ok(Some(f64::NAN))
        })
        .unwrap()])
        .unwrap();
    let order = SortOrder::new(vec![SortClause::new("value", SortDirection::Ascending)]).unwrap();
    assert_eq!(
        unordered.sorted_indices(&order, &source[..1]),
        Err(SortError::UnorderedColumn("value".into()))
    );
    let mut indices = [0usize];
    assert_eq!(
        unordered.sort_indices(&order, &source, &mut indices),
        Err(SortError::UnorderedColumn("value".into()))
    );
    assert_eq!(indices, [0]);
}

#[gpui_kit::test]
fn runtime_resolved_context_changes_preserve_real_table_selection(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::table::{TableSelection, TableState};
    use gpui_kit::{AppContext as _, Empty};
    use gpui_table::runtime::{set_table_ordering, set_table_resolved_sort_columns};
    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| TableState::new(RecordTableDelegate::new(records()), window, cx))
        })
        .unwrap();
    table.update(cx, |table, cx| {
        table.set_selected_row(2, cx);
        set_table_resolved_sort_columns(table, resolved_columns(2), cx).unwrap();
        set_table_ordering(table, resolved_order(), cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(2));
        set_table_resolved_sort_columns(table, resolved_columns(-20), cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(1));
        let before = table.selection();
        assert!(set_table_resolved_sort_columns(table, Default::default(), cx).is_err());
        assert_eq!(table.selection(), before);
    });
}

fn presentation(key: &'static str) -> gpui_table::runtime::ResolvedTableColumn<Record> {
    use gpui_kit::{IntoElement as _, ParentElement as _};
    gpui_table::runtime::ResolvedTableColumn::new(
        gpui_kit::component::table::Column::new(key, key)
            .width(180.)
            .sortable(),
        |row: &Record, _, _| gpui_kit::div().child(row.id.to_string()).into_any_element(),
    )
    .unwrap()
}

#[gpui_kit::test]
fn dragged_columns_keep_their_renderers_and_sort_keys(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::table::{DataTable, TableDelegate as _, TableState};
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        Window, div, point, px,
    };
    use gpui_table::runtime::set_table_resolved_columns;

    struct Preview(Entity<TableState<RecordTableDelegate>>);
    impl Render for Preview {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(DataTable::new(&self.0))
        }
    }

    cx.update(gpui_kit::init);
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut delegate = RecordTableDelegate::new(records());
        delegate
            .set_resolved_sort_columns(resolved_columns(2))
            .unwrap();
        delegate
            .set_resolved_table_columns(vec![presentation("resolved_score")])
            .unwrap();
        Preview(cx.new(|cx| TableState::new(delegate, window, cx)))
    });
    let table = view.read_with(cx, |view, _| view.0.clone());
    table.update(cx, |table, cx| table.set_selected_cell(1, 1, cx));
    cx.update(|window, cx| {
        window.render_frame(cx);
        // Move Category past Score. The calculated cells must move with their header.
        let from = window.find(("col-header", 0_usize)).bounds().center();
        let to = window.find(("col-header", 1_usize)).bounds().center();
        window.drag(from, to + point(px(15.), px(0.)), cx);
        window.render_frame(cx);
        let delegate = table.read(cx).delegate();
        assert_eq!(delegate.column(0, cx).key.as_ref(), "score");
        assert_eq!(delegate.column(1, cx).key.as_ref(), "category_key");
        let cell = window.find("calculated-score-3").bounds().center();
        assert!(cell.x < window.find(("col-header", 0_usize)).bounds().right());
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert_eq!(table.read(cx).selected_cell(), Some((1, 0)));
        window.click(("icon-sort", 0_usize), cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let delegate = table.read(cx).delegate();
        assert_eq!(delegate.ordering().clauses()[0].column(), "score");
        assert_eq!(visible_ids(delegate), [2, 1, 3]);

        // Moving an application-provided column into the native set must also work.
        window.render_frame(cx);
        let from = window.find(("col-header", 4_usize)).bounds().center();
        let to = window.find(("col-header", 0_usize)).bounds().center();
        window.drag(from, to - point(px(15.), px(0.)), cx);
        window.render_frame(cx);
        assert_eq!(
            table.read(cx).delegate().column(0, cx).key.as_ref(),
            "resolved_score"
        );
        window.click(("icon-sort", 0_usize), cx);
    });
    cx.run_until_parked();
    table.update(cx, |table, cx| {
        assert_eq!(
            table.delegate().ordering().clauses()[0].column(),
            "resolved_score"
        );
        table.set_selected_cell(0, 1, cx);
        assert!(set_table_resolved_columns(table, vec![presentation("score")], cx).is_err());
        assert_eq!(
            table.delegate().column(0, cx).key.as_ref(),
            "resolved_score"
        );
        assert_eq!(table.selected_cell(), Some((0, 1)));
        set_table_resolved_columns(table, Vec::new(), cx).unwrap();
        assert_eq!(
            table.headers(cx),
            ["Score", "Category", "Optional", "Label"]
        );
        assert_eq!(table.selected_cell(), Some((0, 0)));
    });
}

#[gpui_kit::test]
fn removing_a_dragged_resolved_column_clears_its_selection(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::table::{TableDelegate as _, TableSelection, TableState};
    use gpui_kit::{AppContext as _, Empty};
    use gpui_table::runtime::set_table_resolved_columns;

    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            let mut delegate = RecordTableDelegate::new(records());
            delegate
                .set_resolved_sort_columns(resolved_columns(2))
                .unwrap();
            delegate
                .set_resolved_table_columns(vec![presentation("resolved_score")])
                .unwrap();
            let table = cx.new(|cx| TableState::new(delegate, window, cx));
            table.update(cx, |table, cx| {
                table.set_selected_col(4, cx);
                table.delegate_mut().move_column(4, 0, window, cx);
            });
            table
        })
        .unwrap();
    cx.run_until_parked();
    table.update(cx, |table, cx| {
        let moved = table.selection();
        set_table_resolved_columns(table, Vec::new(), cx).unwrap();
        assert_eq!(table.selection(), TableSelection::None);
        assert_eq!(moved, TableSelection::Column(0));
    });
}

#[gpui_kit::test]
fn filtered_replacement_retains_record_and_presentation_column_identity(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::table::{TableSelection, TableState};
    use gpui_kit::{AppContext as _, Empty};
    use gpui_table::runtime::{
        TableRowSelection, selection, set_table_ordering, set_table_resolved_columns,
        set_table_resolved_sort_columns,
    };
    use gpui_table::sort::{ResolvedSortColumn, ResolvedSortColumns};
    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            let mut delegate = RecordTableDelegate::new(records());
            delegate
                .set_resolved_sort_columns(
                    ResolvedSortColumns::new([
                        ResolvedSortColumn::new("resolved_score", |row: &Record| Ok(row.optional))
                            .unwrap(),
                        ResolvedSortColumn::new("other", |row: &Record| Ok(Some(row.id))).unwrap(),
                    ])
                    .unwrap(),
                )
                .unwrap();
            delegate
                .set_resolved_table_columns(vec![
                    presentation("resolved_score"),
                    presentation("other"),
                ])
                .unwrap();
            cx.new(|cx| TableState::new(delegate, window, cx))
        })
        .unwrap();
    table.update(cx, |table, cx| {
        let native = <Record as gpui_table::TableRowMeta>::table_columns().len();
        table.set_selected_cell(2, native, cx); // id 1
        let retained = TableRowSelection::capture(table);
        assert_eq!(retained.row_id(), Some(&1));
        table.delegate_mut().set_filter_values(RecordFilterValues {
            category: "a".into(),
        });
        retained.clone().restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Cell(1, native));
        set_table_ordering(
            table,
            SortOrder::new(vec![SortClause::new(
                "resolved_score",
                SortDirection::Ascending,
            )])
            .unwrap(),
            cx,
        )
        .unwrap();
        assert_eq!(visible_ids(table.delegate()), [1, 3]);
        assert_eq!(table.selection(), TableSelection::Cell(0, native));
        set_table_resolved_sort_columns(
            table,
            ResolvedSortColumns::new([
                ResolvedSortColumn::new("resolved_score", |row: &Record| Ok(Some(-row.score)))
                    .unwrap(),
                ResolvedSortColumn::new("other", |row: &Record| Ok(Some(row.id))).unwrap(),
            ])
            .unwrap(),
            cx,
        )
        .unwrap();
        assert_eq!(visible_ids(table.delegate()), [3, 1]);
        assert_eq!(table.selection(), TableSelection::Cell(1, native));
        set_table_resolved_columns(
            table,
            vec![presentation("other"), presentation("resolved_score")],
            cx,
        )
        .unwrap();
        assert_eq!(table.selection(), TableSelection::Cell(1, native + 1));
        assert!(set_table_resolved_sort_columns(table, Default::default(), cx).is_err());
        assert_eq!(table.selection(), TableSelection::Cell(1, native + 1));
        set_table_resolved_columns(table, vec![presentation("other")], cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(1));

        // Retain the original snapshot across a different page and changed row order.
        table.delegate_mut().rows = records().into_iter().filter(|row| row.id == 2).collect();
        table.delegate().refresh_filtered_rows();
        retained.clone().restore(table, cx);
        assert_eq!(table.selection(), TableSelection::None);
        table.delegate_mut().rows = records().into_iter().rev().collect();
        table.delegate_mut().clear_filter_values();
        table.delegate().refresh_filtered_rows();
        retained.restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Cell(1, native));
        assert_eq!(TableRowSelection::capture(table).row_id(), Some(&1));

        table.set_selection(TableSelection::Column(native), cx);
        set_table_resolved_columns(
            table,
            vec![presentation("resolved_score"), presentation("other")],
            cx,
        )
        .unwrap();
        assert_eq!(table.selection(), TableSelection::Column(native + 1));
        let retained_column = TableRowSelection::capture(table);
        selection::enable_row_selection(table);
        selection::select_row(table, 1, gpui_kit::Modifiers::none(), cx);
        retained_column.clone().restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Column(native + 1));
        assert!(selection::selected_rows(table).is_empty());
        // Removing a cell's column starts a new range at the cell's row.
        selection::select_row(table, 2, gpui_kit::Modifiers::none(), cx);
        table.set_selected_cell(0, native + 1, cx);
        let retained_cell = TableRowSelection::capture(table);
        set_table_resolved_columns(table, vec![presentation("resolved_score")], cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(0));
        assert_eq!(selection::row_selection_cursor(table), Some(0));
        assert_eq!(selection::row_selection_anchor(table), Some(0));
        selection::select_row(
            table,
            1,
            gpui_kit::Modifiers {
                shift: true,
                ..gpui_kit::Modifiers::none()
            },
            cx,
        );
        assert_eq!(selection::selected_rows(table), [0, 1]);
        selection::clear_selection(table, cx);
        retained_cell.restore(table, cx);
        assert_eq!(table.selection(), TableSelection::Row(0));
        assert_eq!(selection::selected_rows(table), [0]);
        retained_column.restore(table, cx);
        assert_eq!(table.selection(), TableSelection::None);
        assert!(selection::selected_rows(table).is_empty());
        for selection in [TableSelection::Row(99), TableSelection::Cell(99, 0)] {
            table.set_selection(selection, cx);
            let stale = TableRowSelection::capture(table);
            assert_eq!(stale.row_id(), None);
            stale.restore(table, cx);
            assert_eq!(table.selection(), TableSelection::None);
        }
    });
}

#[test]
fn resolved_replacement_keeps_presentation_and_allowed_keys_valid_without_visible_rows() {
    let mut delegate = RecordTableDelegate::new(records());
    delegate.set_row_scope(|_| false);
    delegate
        .set_resolved_sort_columns(resolved_columns(2))
        .unwrap();
    delegate
        .set_resolved_table_columns(vec![presentation("resolved_score")])
        .unwrap();
    assert_eq!(
        delegate.set_resolved_sort_columns(Default::default()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    assert_eq!(
        delegate.resolved_table_columns()[0].column().key.as_ref(),
        "resolved_score"
    );
    delegate.set_resolved_table_columns(Vec::new()).unwrap();
    delegate
        .set_allowed_sort_columns(["resolved_score"])
        .unwrap();
    assert_eq!(
        delegate.set_resolved_sort_columns(Default::default()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    delegate.set_ordering(resolved_order()).unwrap();
    delegate.clear_row_scope();
    assert_eq!(visible_ids(&delegate), [3, 2, 1]);
    delegate.rows.clear();
    delegate.refresh_filtered_rows();
    assert_eq!(
        delegate.set_resolved_sort_columns(Default::default()),
        Err(SortError::UnsupportedColumn("resolved_score".into()))
    );
    assert_eq!(delegate.ordering(), &resolved_order());
    assert_eq!(
        delegate.resolved_sort_columns().keys().collect::<Vec<_>>(),
        ["resolved_score"]
    );
}

#[gpui_kit::test]
fn excluded_header_action_cannot_change_filtered_order_or_selection(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::table::{ColumnSort, TableDelegate as _, TableSelection, TableState};
    use gpui_kit::{AppContext as _, Empty};
    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            let mut delegate = RecordTableDelegate::new(records());
            delegate.set_filter_values(RecordFilterValues {
                category: "a".into(),
            });
            delegate.set_allowed_sort_columns(["category_key"]).unwrap();
            delegate
                .set_ordering(
                    SortOrder::new(vec![SortClause::new(
                        "category_key",
                        SortDirection::Ascending,
                    )])
                    .unwrap(),
                )
                .unwrap();
            cx.new(|cx| TableState::new(delegate, window, cx))
        })
        .unwrap();
    table.update(cx, |table, cx| {
        table.set_selected_row(1, cx);
        assert!(table.delegate().column(1, cx).sort.is_none());
    });
    for action in [ColumnSort::Ascending, ColumnSort::Default] {
        window
            .update(cx, |_, window, cx| {
                table.update(cx, |table, cx| {
                    table.delegate_mut().perform_sort(1, action, window, cx);
                });
            })
            .unwrap();
        cx.run_until_parked();
        table.read_with(cx, |table, _| {
            assert_eq!(
                table.delegate().sort_error(),
                Some(SortError::UnsupportedColumn("score".into()))
            );
            assert_eq!(visible_ids(table.delegate()), [1, 3]);
            assert_eq!(table.selection(), TableSelection::Row(1));
        });
    }
}

#[gpui_kit::test]
fn enabling_multi_row_selection_keeps_the_current_record(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::table::TableState;
    use gpui_kit::{AppContext as _, Empty, Modifiers};
    use gpui_table::runtime::{selection, set_table_ordering};

    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| TableState::new(RecordTableDelegate::new(records()), window, cx))
        })
        .unwrap();
    table.update(cx, |table, cx| {
        table.set_selected_row(0, cx);
        selection::enable_row_selection(table);
        assert_eq!(selection::selected_rows(table), [0]);
        set_table_ordering(table, order(), cx).unwrap();
        assert_eq!(selection::selected_rows(table), [1]);
        selection::select_row(table, 2, Modifiers::secondary_key(cx), cx);
        selection::enable_row_selection(table);
        assert_eq!(selection::selected_rows(table), [1, 2]);
    });
}

#[gpui_kit::test]
fn native_row_changes_supersede_stale_multi_row_selection(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::table::TableSelection;
    use gpui_kit::{AppContext as _, Empty, Modifiers};
    use gpui_table::runtime::{TableRowSelection, selection, set_table_ordering};

    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| {
                selection::new_multi_row_table(RecordTableDelegate::new(records()), window, cx)
            })
        })
        .unwrap();
    table.update(cx, |table, cx| {
        table.set_selected_row(0, cx);
        set_table_ordering(table, order(), cx).unwrap();
        assert_eq!(table.selection(), TableSelection::Row(1));
        assert_eq!(selection::selected_rows(table), [1]);

        selection::select_row(table, 2, Modifiers::secondary_key(cx), cx);
        assert_eq!(selection::selected_rows(table), [1, 2]);
        table.set_selected_row(0, cx);
        assert_eq!(TableRowSelection::capture(table).row_ids(), [1]);
        set_table_ordering(table, SortOrder::default(), cx).unwrap();
        assert_eq!(selection::selected_rows(table), [2]);
        assert_eq!(selection::row_selection_cursor(table), Some(2));
        assert_eq!(selection::row_selection_anchor(table), Some(2));

        table.clear_selection(cx);
        assert!(selection::selected_rows(table).is_empty());
        set_table_ordering(table, order(), cx).unwrap();
        assert_eq!(selection::row_selection_cursor(table), None);
        assert_eq!(selection::row_selection_anchor(table), None);

        selection::select_row(table, 0, Modifiers::none(), cx);
        selection::select_row(table, 0, Modifiers::secondary_key(cx), cx);
        assert!(selection::selected_rows(table).is_empty());
        table.set_selected_row(0, cx);
        set_table_ordering(table, SortOrder::default(), cx).unwrap();
        assert_eq!(selection::selected_rows(table), [2]);
    });
}

#[gpui_kit::test]
fn deleting_the_last_selected_record_clears_multi_row_state(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::table::TableSelection;
    use gpui_kit::{AppContext as _, Empty, Modifiers};
    use gpui_table::runtime::{TableRowSelection, selection};

    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| {
                selection::new_multi_row_table(RecordTableDelegate::new(records()), window, cx)
            })
        })
        .unwrap();
    table.update(cx, |table, cx| {
        selection::select_row(table, 0, Modifiers::none(), cx);
        let mut snapshot = TableRowSelection::capture(table);
        let revision = snapshot.selection_revision();
        snapshot.remove_row_id(&3);
        table.delegate_mut().rows.remove(0);
        table.refresh(cx);
        snapshot.restore(table, cx);

        assert_eq!(table.selection(), TableSelection::None);
        assert!(selection::selected_rows(table).is_empty());
        assert_eq!(selection::row_selection_cursor(table), None);
        assert_eq!(selection::row_selection_anchor(table), None);
        assert!(TableRowSelection::capture(table).row_ids().is_empty());
        assert_eq!(selection::selection_revision(table), revision);
    });
}

#[gpui_kit::test]
fn deselected_range_anchor_follows_its_record_across_sorting(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::{AppContext as _, Empty, Modifiers};
    use gpui_table::runtime::{selection, set_table_ordering};

    cx.update(gpui_kit::init);
    let window = cx.add_window(|_, _| Empty);
    let table = window
        .update(cx, |_, window, cx| {
            cx.new(|cx| {
                selection::new_multi_row_table(RecordTableDelegate::new(records()), window, cx)
            })
        })
        .unwrap();
    table.update(cx, |table, cx| {
        selection::select_row(table, 0, Modifiers::none(), cx);
        selection::select_row(table, 0, Modifiers::secondary_key(cx), cx);
        assert!(selection::selected_rows(table).is_empty());
        assert_eq!(selection::row_selection_anchor(table), Some(0));
        set_table_ordering(table, order(), cx).unwrap();
        assert!(selection::selected_rows(table).is_empty());
        assert_eq!(selection::row_selection_anchor(table), Some(1));
        assert_eq!(selection::row_selection_cursor(table), Some(1));
        selection::select_row(
            table,
            2,
            Modifiers {
                shift: true,
                ..Modifiers::none()
            },
            cx,
        );
        assert_eq!(selection::selected_rows(table), [1, 2]);
    });
}

#[gpui_kit::test]
fn delegate_selection_handles_native_modifiers_keys_and_reordering(
    cx: &mut gpui_kit::TestAppContext,
) {
    use gpui_kit::component::{
        Root,
        table::{DataTable, TableState},
    };
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
        Window,
    };
    use gpui_kit::{InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
    use gpui_table::runtime::{TableRowSelection, selection, set_table_ordering};
    struct Preview(Entity<TableState<RecordTableDelegate>>);
    impl Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            selection::selection_scope(&self.0, window, cx)
                .size_full()
                .child(DataTable::new(&self.0).stripe(true))
        }
    }
    cx.update(gpui_kit::init);
    let mut table = None;
    let window = cx.open_window(
        gpui_kit::size(gpui_kit::px(700.), gpui_kit::px(500.)),
        |window, cx| {
            let state = cx.new(|cx| {
                selection::new_multi_row_table(RecordTableDelegate::new(records()), window, cx)
            });
            table = Some(state.clone());
            let preview = cx.new(|_| Preview(state));
            Root::new(preview, window, cx)
        },
    );
    let table = table.unwrap();
    let mut visual = gpui_kit::VisualTestContext::from_window(window.into(), cx);
    visual.update(|window, cx| {
        window.render_frame(cx);
        for (row, modifiers) in [
            (0_usize, Modifiers::none()),
            (2_usize, Modifiers::secondary_key(cx)),
        ] {
            let position = window.find(("row", row)).bounds().center();
            window.dispatch_event(
                MouseDownEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count: 1,
                    first_mouse: false,
                }
                .to_platform_input(),
                cx,
            );
            window.dispatch_event(
                MouseUpEvent {
                    button: MouseButton::Left,
                    position,
                    modifiers,
                    click_count: 1,
                }
                .to_platform_input(),
                cx,
            );
            window.render_frame(cx);
        }
        assert_eq!(selection::selected_rows(table.read(cx)), [0, 2]);
    });
    visual.simulate_keystrokes("shift-up");
    visual.update(|_, cx| {
        assert_eq!(selection::selected_rows(table.read(cx)), [1, 2]);
        table.update(cx, |table, cx| {
            let ids = TableRowSelection::capture(table).row_ids().to_vec();
            set_table_ordering(table, order(), cx).unwrap();
            let mut after = TableRowSelection::capture(table).row_ids().to_vec();
            after.sort_unstable();
            let mut ids = ids;
            ids.sort_unstable();
            assert_eq!(after, ids);
        });
    });
    visual.simulate_keystrokes("escape");
    visual.update(|window, cx| {
        assert!(selection::selected_rows(table.read(cx)).is_empty());
        window.press("secondary-a", cx);
        assert_eq!(selection::selected_rows(table.read(cx)), [0, 1, 2]);
        let revision = selection::selection_revision(table.read(cx));
        table.update(cx, |table, _| table.row_selectable = false);
        window.press("escape", cx);
        window.press("secondary-a", cx);
        assert!(selection::selected_rows(table.read(cx)).is_empty());
        table.update(cx, |table, cx| {
            table.row_selectable = true;
            table.set_selected_row(0, cx);
        });
        assert_eq!(selection::selected_rows(table.read(cx)), [0]);
        assert_eq!(selection::selection_revision(table.read(cx)), revision + 1);
    });
}

#[gpui_kit::test]
fn table_and_grid_preserve_record_commands_and_one_tab_stop(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::component::{
        Root,
        button::Button,
        table::{DataTable, TableState},
        v_flex,
    };
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
        ParentElement as _, Render, Styled as _, Window,
    };
    use gpui_table::runtime::selection;
    use std::{cell::Cell, rc::Rc};
    #[derive(gpui_kit::Action, Clone, Debug, PartialEq)]
    #[action(namespace = table_focus_test, no_json)]
    struct Open;
    #[derive(gpui_kit::Action, Clone, Debug, PartialEq)]
    #[action(namespace = table_focus_test, no_json)]
    struct Next;
    #[derive(gpui_kit::Action, Clone, Debug, PartialEq)]
    #[action(namespace = table_focus_test, no_json)]
    struct Previous;
    struct Preview {
        table: Entity<TableState<RecordTableDelegate>>,
        grid: bool,
        opened: Rc<Cell<usize>>,
    }
    impl Render for Preview {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let list = if self.grid {
                selection::selection_container(&self.table, window, cx)
                    .size_full()
                    .into_any_element()
            } else {
                selection::selection_scope(&self.table, window, cx)
                    .size_full()
                    .child(DataTable::new(&self.table))
                    .into_any_element()
            };
            let opened = self.opened.clone();
            v_flex()
                .size_full()
                .key_context("RecordListTest")
                .on_action(move |_: &Open, _, _| opened.set(opened.get() + 1))
                .on_action(|_: &Next, window, cx| window.focus_next(cx))
                .on_action(|_: &Previous, window, cx| window.focus_prev(cx))
                .child(Button::new("before").label("Before"))
                .child(list)
                .child(Button::new("after").label("After"))
        }
    }
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            gpui_kit::KeyBinding::new("enter", Open, Some("RecordListTest > DataTable")),
            gpui_kit::KeyBinding::new("tab", Next, Some("RecordListTest > DataTable")),
            gpui_kit::KeyBinding::new("shift-tab", Previous, Some("RecordListTest > DataTable")),
        ]);
    });
    for grid in [false, true] {
        let opened = Rc::new(Cell::new(0));
        let mut table = None;
        let handle = cx.open_window(
            gpui_kit::size(gpui_kit::px(700.), gpui_kit::px(500.)),
            |window, cx| {
                let state = cx.new(|cx| {
                    selection::new_multi_row_table(RecordTableDelegate::new(records()), window, cx)
                });
                table = Some(state.clone());
                let view = cx.new(|_| Preview {
                    table: state,
                    grid,
                    opened: opened.clone(),
                });
                Root::new(view, window, cx)
            },
        );
        let table = table.unwrap();
        let mut visual = gpui_kit::VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| {
            window.render_frame(cx);
            table.focus_handle(cx).focus(window, cx);
            window.press("enter", cx);
            assert_eq!(
                opened.get(),
                1,
                "record command reaches the owning page, grid={grid}"
            );
            window.press("shift-tab", cx);
            window.render_frame(cx);
            assert_eq!(window.find("before").focused(), Some(true), "grid={grid}");
            window.press("tab", cx);
            window.render_frame(cx);
            assert!(table.focus_handle(cx).is_focused(window), "grid={grid}");
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(window.find("after").focused(), Some(true), "grid={grid}");
        });
    }
}
