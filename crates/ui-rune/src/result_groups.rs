#![allow(dead_code)]
//! Section layout for the Home list.
//!
//! Search results are one ranked list — the ranking already decides the order, so
//! a query is never partitioned into sections; a single `Search Results` heading
//! carries the count. Home does group its rows (Favorites, Suggestions, Commands,
//! running tasks), and each section is a contiguous run of that list, which is
//! what keeps selection an index into `engine.results()`.

/// One visual slot in the results list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ResultSlot {
    Heading(&'static str),
    Row(usize),
}

/// Slots for Home: a heading is inserted immediately before the first row of its
/// section, and every row appears exactly once.
pub(crate) fn home_slots(row_count: usize, headings: &[(usize, &'static str)]) -> Vec<ResultSlot> {
    let mut slots = Vec::with_capacity(row_count + headings.len());
    for index in 0..row_count {
        if let Some((_, label)) = headings.iter().find(|(first, _)| *first == index) {
            slots.push(ResultSlot::Heading(label));
        }
        slots.push(ResultSlot::Row(index));
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_headings_land_before_their_first_row() {
        let slots = home_slots(4, &[(0, "Favorites"), (2, "Commands")]);
        assert_eq!(
            slots,
            vec![
                ResultSlot::Heading("Favorites"),
                ResultSlot::Row(0),
                ResultSlot::Row(1),
                ResultSlot::Heading("Commands"),
                ResultSlot::Row(2),
                ResultSlot::Row(3),
            ]
        );
    }

    #[test]
    fn every_home_heading_has_a_row_after_it() {
        let slots = home_slots(3, &[(0, "Suggestions"), (2, "Commands")]);
        for (index, slot) in slots.iter().enumerate() {
            if matches!(slot, ResultSlot::Heading(_)) {
                assert!(
                    matches!(slots.get(index + 1), Some(ResultSlot::Row(_))),
                    "heading {slot:?} has no rows after it"
                );
            }
        }
    }

    #[test]
    fn home_rows_are_never_duplicated_or_dropped() {
        let slots = home_slots(5, &[(1, "Suggestions")]);
        let rows = slots
            .iter()
            .filter_map(|slot| match slot {
                ResultSlot::Row(index) => Some(*index),
                ResultSlot::Heading(_) => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, vec![0, 1, 2, 3, 4]);
    }
}
