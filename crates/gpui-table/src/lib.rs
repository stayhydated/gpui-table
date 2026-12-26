//! Facade crate for the `gpui-table` ecosystem.
//!
//! Public API is namespaced by responsibility:
//! - `gpui_table::core` for pure filter semantics
//! - `gpui_table::mcp` for experimental MCP table query integration
//! - `gpui_table::runtime` for GPUI-facing traits/helpers
//! - `gpui_table::schema` for metadata and registry types
//! - root-level proc macros from `gpui-table-derive`, including
//!   `GpuiTableFilterShape` for adapting existing filter shapes
//!
//! Concrete filter widgets and component-owned helpers live in
//! `gpui-table-component` and are intentionally not re-exported from this
//! facade.
//!
//! The facade owns the stable paths that macro-generated code names. Changes to
//! root re-exports, `runtime::generated_filters`, `registry`, `__deps`, or
//! `__private` must stay aligned with `gpui-table-derive`, examples, and UI
//! compile-fail fixtures.
//!
//! # Quick Start
//!
//! ```ignore
//! use gpui_table::GpuiTable;
//!
//! #[derive(Clone, GpuiTable)]
//! struct User {
//!     name: String,
//!     age: u8,
//! }
//! ```
//!
//! # Filter Feature Requirements
//!
//! - `gpui_table_component::NumberRangeFilter` requires the `rust_decimal` feature.
//! - `gpui_table_component::DateRangeFilter` requires the `jiff` feature.
//! - Filtering SpacetimeDB `Timestamp`/`TimeDuration` with range filters requires the `spacetimedb` feature.
//! - Field filters require `#[gpui_table(filters)]` or `#[gpui_table(mcp)]`.
//!   Both generate filter entities and matching logic.
//!
//! These are validated during macro expansion with direct compile-time errors.

extern crate self as gpui_table;

#[cfg(feature = "derive")]
pub use gpui_table_derive::*;

pub use gpui_table_core as core;
pub use gpui_table_core::filter;
pub use gpui_table_core::sort;
#[cfg(feature = "mcp")]
pub use gpui_table_mcp as mcp;
pub use gpui_table_runtime as runtime;
pub use gpui_table_runtime::{
    FilterEntitiesExt, FilterSidebarData, FilterSidebarGroup, FilterSidebarItem, TableCell,
    TableDataLoader, TableId, TableLoader, TableRowContextMenu, TableRowGeneratedContextMenu,
    TableRowMeta, TableRowStyle,
};
pub use gpui_table_schema as schema;
pub use gpui_table_schema::registry;

/// Typed JSON codec used by generated table-filter presets.
pub trait FilterPresetValue: Default + Clone + Send + 'static {
    /// Encode this typed filter value for a saved preset.
    fn to_preset_json(&self) -> serde_json::Value;

    /// Decode and validate this typed filter value from a saved preset.
    fn from_preset_json(value: &serde_json::Value) -> Result<Self, String>;
}

impl FilterPresetValue for filter::TextValue {
    fn to_preset_json(&self) -> serde_json::Value {
        serde_json::Value::String(self.0.clone())
    }

    fn from_preset_json(value: &serde_json::Value) -> Result<Self, String> {
        value
            .as_str()
            .map(Self::from)
            .ok_or_else(|| "text filter preset must be a string".to_string())
    }
}

impl<T> FilterPresetValue for filter::FacetedValue<T>
where
    T: filter::FilterValue + Clone + Send + 'static,
{
    fn to_preset_json(&self) -> serde_json::Value {
        let mut values = self
            .iter()
            .map(filter::FilterValue::to_filter_string)
            .collect::<Vec<_>>();
        values.sort();
        serde_json::Value::Array(values.into_iter().map(serde_json::Value::String).collect())
    }

    fn from_preset_json(value: &serde_json::Value) -> Result<Self, String> {
        let values = value
            .as_array()
            .ok_or_else(|| "faceted filter preset must be an array".to_string())?;
        values
            .iter()
            .map(|value| {
                let value = value
                    .as_str()
                    .ok_or_else(|| "faceted filter preset entries must be strings".to_string())?;
                T::from_filter_string(value)
                    .ok_or_else(|| format!("invalid faceted filter preset value `{value}`"))
            })
            .collect::<Result<std::collections::HashSet<_>, _>>()
            .map(Self)
    }
}

impl<T> FilterPresetValue for filter::RangeValue<T>
where
    T: Clone + PartialOrd + ToString + std::str::FromStr + Send + 'static,
    T::Err: std::fmt::Display,
{
    fn to_preset_json(&self) -> serde_json::Value {
        serde_json::json!({
            "min": self.0.as_ref().map(format_range_preset_bound),
            "max": self.1.as_ref().map(format_range_preset_bound),
        })
    }

    fn from_preset_json(value: &serde_json::Value) -> Result<Self, String> {
        let object = value
            .as_object()
            .ok_or_else(|| "range filter preset must be an object".to_string())?;
        let parse_bound = |name: &str| -> Result<Option<T>, String> {
            match object.get(name) {
                None | Some(serde_json::Value::Null) => Ok(None),
                Some(serde_json::Value::String(value)) => parse_range_preset_bound::<T>(value)
                    .map(Some)
                    .map_err(|error| format!("invalid range {name} `{value}`: {error}")),
                Some(_) => Err(format!(
                    "range filter preset `{name}` must be a string or null"
                )),
            }
        };
        Ok(Self(parse_bound("min")?, parse_bound("max")?))
    }
}

fn format_range_preset_bound<T: ToString + 'static>(value: &T) -> String {
    #[cfg(feature = "jiff")]
    if let Some(date) = (value as &dyn std::any::Any).downcast_ref::<jiff::civil::Date>()
        && date.year() < 0
    {
        // Preserve the spelling used by earlier versions for saved BCE ranges.
        return format!("-{:04}-{:02}-{:02}", -date.year(), date.month(), date.day());
    }
    value.to_string()
}

fn parse_range_preset_bound<T: std::str::FromStr + 'static>(value: &str) -> Result<T, T::Err> {
    #[cfg(feature = "jiff")]
    if std::any::TypeId::of::<T>() == std::any::TypeId::of::<jiff::civil::Date>()
        && let [b'-', a, b, c, d, b'-', e, f, b'-', g, h] = *value.as_bytes()
        && [a, b, c, d] != [b'0'; 4]
        && [a, b, c, d, e, f, g, h].iter().all(u8::is_ascii_digit)
    {
        // Accept the former four-digit BCE spelling, but leave validation
        // (including out-of-range values) to the actual Jiff parser.
        return format!("-00{}", &value[1..]).parse();
    }
    value.parse()
}

impl<T> FilterPresetValue for filter::SingleValue<T>
where
    T: filter::FilterValue + Clone + PartialEq + Send + 'static,
{
    fn to_preset_json(&self) -> serde_json::Value {
        self.value().map_or(serde_json::Value::Null, |value| {
            serde_json::Value::String(value.to_filter_string())
        })
    }

    fn from_preset_json(value: &serde_json::Value) -> Result<Self, String> {
        match value {
            serde_json::Value::Null => Ok(Self::default()),
            serde_json::Value::String(value) => T::from_filter_string(value)
                .map(|value| Self(Some(value)))
                .ok_or_else(|| format!("invalid single filter preset value `{value}`")),
            _ => Err("single filter preset must be a string or null".to_string()),
        }
    }
}

#[cfg(test)]
mod filter_preset_tests {
    use super::{FilterPresetValue as _, filter};

    #[test]
    fn typed_filter_values_round_trip_through_json() {
        let text = filter::TextValue::from("needle");
        assert_eq!(
            filter::TextValue::from_preset_json(&text.to_preset_json()).unwrap(),
            text
        );

        let range = filter::RangeValue(Some(3_i32), Some(9_i32));
        assert_eq!(
            filter::RangeValue::<i32>::from_preset_json(&range.to_preset_json()).unwrap(),
            range
        );

        let facets = filter::FacetedValue(std::collections::HashSet::from([true, false]));
        assert_eq!(
            filter::FacetedValue::<bool>::from_preset_json(&facets.to_preset_json()).unwrap(),
            facets
        );
    }
    #[cfg(feature = "jiff")]
    #[test]
    fn civil_range_presets_keep_old_bce_dates_and_accept_jiff_spelling() {
        use jiff::civil::Date;
        use serde_json::json;

        for (legacy, year, month, day) in [
            ("-0001-01-01", -1, 1, 1),
            ("-0004-02-29", -4, 2, 29),
            ("-9999-12-31", -9999, 12, 31),
            ("2024-02-29", 2024, 2, 29),
        ] {
            let date = Date::new(year, month, day).unwrap();
            let expected = filter::RangeValue(Some(date), None);
            assert_eq!(
                expected.to_preset_json(),
                json!({"min": legacy, "max": null})
            );
            for spelling in [legacy.to_string(), date.to_string()] {
                assert_eq!(
                    filter::RangeValue::<Date>::from_preset_json(
                        &json!({"min": spelling, "max": null})
                    )
                    .unwrap(),
                    expected,
                );
            }
        }
        let earliest = Date::new(-9999, 1, 1).unwrap();
        let latest = Date::new(2024, 2, 29).unwrap();
        assert_eq!(
            filter::RangeValue::<Date>::from_preset_json(
                &json!({"min": "-9999-01-01", "max": "2024-02-29"})
            )
            .unwrap(),
            filter::RangeValue(Some(earliest), Some(latest)),
        );
        let max_only = filter::RangeValue(None, Some(earliest));
        assert_eq!(
            max_only.to_preset_json(),
            json!({"min": null, "max": "-9999-01-01"})
        );

        for invalid in ["-0000-01-01", "-0001-02-29", "-010000-01-01"] {
            assert!(
                filter::RangeValue::<Date>::from_preset_json(&json!({"min": invalid, "max": null}))
                    .is_err(),
                "unexpectedly decoded {invalid}"
            );
        }
    }
}

/// Hidden dependency surface used by macro-generated code.
#[doc(hidden)]
pub mod __deps {
    #[cfg(feature = "jiff")]
    pub use jiff;
    #[cfg(feature = "rust_decimal")]
    pub use rust_decimal;
    pub use serde_json;
}

/// Hidden runtime bridge used by macro-generated code.
#[doc(hidden)]
pub mod __private {
    pub use gpui_table_runtime::__private::LoadMoreDelegate;
}
