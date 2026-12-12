use gpui_table_core::sort::{
    NullPlacement, ResolvedSortColumn, ResolvedSortColumns, SortClause, SortDirection, SortError,
    SortOrder, SortableRow, compare_values,
};
use proptest::prelude::*;
use std::cmp::Ordering;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Row {
    id: usize,
    value: Option<i64>,
}

impl SortableRow for Row {
    fn sortable_columns() -> &'static [&'static str] {
        &["native"]
    }

    fn compare_sort_clause(
        &self,
        other: &Self,
        clause: &SortClause,
    ) -> Result<Ordering, SortError> {
        compare_values(self.value.as_ref(), other.value.as_ref(), clause)
    }

    fn compare_sort_identity(&self, other: &Self) -> Result<Ordering, SortError> {
        Ok(self.id.cmp(&other.id))
    }
}

proptest! {
    #[test]
    fn resolved_and_native_keys_agree_for_subsets_and_complete_sources(
        values in prop::collection::vec(prop::option::of(-100i64..=100), 0..64),
        descending in any::<bool>(),
        nulls_first in any::<bool>(),
    ) {
        let count = values.len();
        let rows = values.into_iter().enumerate().map(|(index, value)| Row { id: count - index, value }).collect::<Vec<_>>();
        // Bounded values permit an independent tuple oracle, including descending keys.
        let reference_key = |row: &Row| {
            let null_rank = if row.value.is_none() {
                u8::from(!nulls_first)
            } else {
                u8::from(nulls_first)
            };
            (null_rank, row.value.map(|value| if descending { -value } else { value }), row.id)
        };
        let direction = if descending { SortDirection::Descending } else { SortDirection::Ascending };
        let nulls = if nulls_first { NullPlacement::First } else { NullPlacement::Last };
        let native_order = SortOrder::new(vec![SortClause::new("native", direction).with_nulls(nulls)]).unwrap();
        let resolved_order = SortOrder::new(vec![SortClause::new("resolved", direction).with_nulls(nulls)]).unwrap();
        let context = ResolvedSortColumns::new([
            ResolvedSortColumn::new("resolved", |row: &Row| Ok(row.value)).unwrap(),
            ResolvedSortColumn::new_cached("cached", |row: &Row| Ok(row.value)).unwrap(),
        ]).unwrap();
        let cached_order = SortOrder::new(vec![SortClause::new("cached", direction).with_nulls(nulls)]).unwrap();
        let mut native = (0..rows.len()).filter(|index| index % 2 == 0).collect::<Vec<_>>();
        let mut resolved = native.clone();
        let mut cached = native.clone();
        let mut expected = native.clone();
        expected.sort_by_key(|index| reference_key(&rows[*index]));
        native_order.sort_indices(&rows, &mut native).unwrap();
        context.sort_indices(&resolved_order, &rows, &mut resolved).unwrap();
        context.sort_indices(&cached_order, &rows, &mut cached).unwrap();
        prop_assert_eq!(&cached, &expected);
        prop_assert_eq!(&native, &expected);
        prop_assert_eq!(resolved, expected);
        let mut expected_rows = rows.clone();
        expected_rows.sort_by_key(reference_key);
        let mut native_rows = rows.clone();
        let mut cached_rows = rows.clone();
        let mut resolved_rows = rows;
        native_order.sort_rows(&mut native_rows).unwrap();
        context.sort_rows(&resolved_order, &mut resolved_rows).unwrap();
        context.sort_rows(&cached_order, &mut cached_rows).unwrap();
        prop_assert_eq!(&cached_rows, &expected_rows);
        prop_assert_eq!(&native_rows, &expected_rows);
        prop_assert_eq!(resolved_rows, expected_rows);
    }
}

#[test]
fn cached_keys_follow_selected_positions_and_only_active_clauses() {
    use std::sync::{Arc, Mutex};

    let visits = Arc::new(Mutex::new(Vec::new()));
    let seen = visits.clone();
    let columns = ResolvedSortColumns::new([
        ResolvedSortColumn::new_cached("group", move |row: &Row| {
            seen.lock().unwrap().push(row.id);
            Ok(Some(row.id % 2))
        })
        .unwrap(),
        ResolvedSortColumn::new("direct", |row: &Row| Ok(row.value)).unwrap(),
        ResolvedSortColumn::new_cached("label", |row: &Row| Ok(Some(row.id.to_string()))).unwrap(),
        ResolvedSortColumn::new_cached("unused", |_: &Row| -> Result<Option<i32>, _> {
            panic!("inactive extractor")
        })
        .unwrap(),
    ])
    .unwrap();
    let rows = (0..10)
        .map(|id| Row {
            id,
            value: Some((id % 3) as i64),
        })
        .collect::<Vec<_>>();
    let order = SortOrder::new(vec![
        SortClause::new("group", SortDirection::Ascending),
        SortClause::new("native", SortDirection::Descending),
        SortClause::new("direct", SortDirection::Ascending),
        SortClause::new("label", SortDirection::Descending),
    ])
    .unwrap();
    let mut invalid = [8, 2, 10];
    assert_eq!(
        columns.sort_indices(&order, &rows, &mut invalid),
        Err(SortError::InvalidRowIndex(10))
    );
    assert_eq!(invalid, [8, 2, 10]);
    let mut indices = [1, 2, 8, 5, 2, 6];
    columns.sort_indices(&order, &rows, &mut indices).unwrap();
    assert_eq!(indices, [8, 2, 2, 6, 5, 1]);
    assert_eq!(*visits.lock().unwrap(), [1, 2, 8, 5, 2, 6]);
}

#[test]
fn cached_preflight_checks_secondary_keys_in_row_order_before_sorting() {
    let columns = ResolvedSortColumns::new([
        ResolvedSortColumn::new_cached("first", |row: &Row| {
            row.value.map(Some).ok_or_else(|| SortError::Calculation {
                column: "first".into(),
                message: "missing".into(),
            })
        })
        .unwrap(),
        ResolvedSortColumn::new_cached("second", |_: &Row| Ok(Some(f64::NAN))).unwrap(),
    ])
    .unwrap();
    let rows = [
        Row { id: 0, value: None },
        Row {
            id: 1,
            value: Some(1),
        },
    ];
    let order = SortOrder::new(vec![
        SortClause::new("first", SortDirection::Ascending),
        SortClause::new("second", SortDirection::Ascending),
    ])
    .unwrap();
    for mut indices in [vec![1], vec![1, 0]] {
        let original = indices.clone();
        assert_eq!(
            columns.sort_indices(&order, &rows, &mut indices),
            Err(SortError::UnorderedColumn("second".into()))
        );
        assert_eq!(indices, original);
    }
}

#[test]
fn existing_constructor_accepts_borrowed_rows_and_keys() {
    fn columns<'a>(_: &'a str) -> [ResolvedSortColumn<&'a str>; 2] {
        [
            ResolvedSortColumn::new("borrowed", |row: &&'a str| Ok(Some(*row))).unwrap(),
            ResolvedSortColumn::new_cached("length", |row: &&'a str| Ok(Some(row.len()))).unwrap(),
        ]
    }
    let local = String::from("local");
    assert_eq!(columns(&local)[0].key(), "borrowed");
}

#[test]
fn cached_keys_can_fail_during_merge_without_applying_a_partial_order() {
    #[derive(Eq, PartialEq)]
    struct Key(usize);

    impl PartialOrd for Key {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            (self.0 % 2 == other.0 % 2).then(|| self.0.cmp(&other.0))
        }
    }

    let columns = ResolvedSortColumns::new([ResolvedSortColumn::new_cached("key", |row: &Row| {
        Ok(Some(Key(row.id)))
    })
    .unwrap()])
    .unwrap();
    let order = SortOrder::new(vec![SortClause::new("key", SortDirection::Ascending)]).unwrap();
    let mut rows = [2, 0, 3, 1].map(|id| Row { id, value: None }).to_vec();
    let original = rows.clone();
    assert_eq!(
        columns.sort_rows(&order, &mut rows),
        Err(SortError::UnorderedColumn("key".into()))
    );
    assert_eq!(rows, original);
}
