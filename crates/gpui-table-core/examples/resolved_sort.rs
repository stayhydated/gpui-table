//! Measure one sorting case per process so peak memory can be compared independently.
//! Run with `cargo run --locked -p gpui-table-core --no-default-features --release
//! --example resolved_sort -- cached-text 100000 refresh`.
//!
//! Choose native, cheap, cached-cheap, text or cached-text. Omit `refresh` for a full sort.
//! The timed region excludes fixture setup, row changes and checking the result.

use gpui_table_core::sort::{
    ResolvedSortColumn, ResolvedSortColumns, SortClause, SortDirection, SortError, SortOrder,
    SortableRow, compare_values,
};
use std::{cmp::Ordering, hint::black_box, time::Instant};

struct Row {
    id: usize,
    number: Option<u32>,
    label: String,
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
        compare_values(self.number.as_ref(), other.number.as_ref(), clause)
    }

    fn compare_sort_identity(&self, other: &Self) -> Result<Ordering, SortError> {
        Ok(self.id.cmp(&other.id))
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let case = args.next().unwrap_or_else(|| "cached-text".into());
    let count: usize = args
        .next()
        .map_or(100_000, |n| n.parse().expect("row count"));
    assert!(count > 0);
    let refresh = args.next().as_deref() == Some("refresh");
    let mut rows: Vec<_> = (0..count)
        .map(|id| {
            let key = (id as u32).wrapping_mul(2_654_435_761) >> 20;
            Row {
                id,
                number: (!id.is_multiple_of(11)).then_some(key),
                label: format!("Zürich / 東京 / Customer {key:04}"),
            }
        })
        .collect();

    let cheap = |row: &Row| Ok(row.number);
    let text = |row: &Row| Ok(row.number.map(|_| row.label.to_lowercase()));
    let column = match case.as_str() {
        "native" => None,
        "cheap" => Some(ResolvedSortColumn::new("key", cheap).unwrap()),
        "cached-cheap" => Some(ResolvedSortColumn::new_cached("key", cheap).unwrap()),
        "text" => Some(ResolvedSortColumn::new("key", text).unwrap()),
        "cached-text" => Some(ResolvedSortColumn::new_cached("key", text).unwrap()),
        _ => panic!("unknown case"),
    };
    let key = if column.is_some() { "key" } else { "native" };
    let order = SortOrder::new(vec![SortClause::new(key, SortDirection::Ascending)]).unwrap();
    let columns = ResolvedSortColumns::new(column).unwrap();
    let mut timings = Vec::new();
    for pass in 0..10 {
        if refresh {
            // Change which records occupy the selected positions before each sort.
            rows.rotate_left(1);
        }
        let mut indices = (0..count)
            .step_by(if refresh { 4 } else { 1 })
            .collect::<Vec<_>>();
        let start = Instant::now();
        columns
            .sort_indices(&order, black_box(&rows), &mut indices)
            .unwrap();
        let elapsed = start.elapsed();
        // The zero-padded suffix gives the same ordering as the numeric key, with nulls last.
        assert!(indices.is_sorted_by_key(|&i| {
            let row = &rows[i];
            (row.number.is_none(), row.number, row.id)
        }));
        if pass > 0 {
            // Discard the warm-up.
            timings.push(elapsed);
        }
    }
    timings.sort_unstable();
    println!(
        "{case} count={count} refresh={refresh} median={:?}",
        timings[timings.len() / 2]
    );
}
