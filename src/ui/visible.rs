//! Which rows of the track list are built. iced diffs, lays out and clips every
//! row of a scrollable on every frame, so 300 rows cost about ten times what 30
//! do (measured with the processor renderer). Rows far from the visible part are
//! left out and one spacer of the same height stands in for each run of them, so
//! the scrollbar and the offset do not change.

/// The fixed height of a row and the gap between rows, in logical pixels.
pub const ROW: f32 = 64.0;
pub const GAP: f32 = 6.0;
/// How much is built above the top of the visible part, and below it. The
/// height of the pane is not known here, so this covers a tall window.
const BEFORE: f32 = 700.0;
const AFTER: f32 = 2600.0;
/// The smallest pane that is assumed: an offset is kept within the list by this much.
const LEAST_VISIBLE: f32 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slot {
    /// Build the row with this index.
    Row(usize),
    /// Leave out this many rows in a row and put a spacer in their place.
    Skip(usize),
}

/// The height of a spacer that stands for `rows` rows.
pub fn skipped_height(rows: usize) -> f32 {
    rows as f32 * ROW + rows.saturating_sub(1) as f32 * GAP
}

/// The rows to build for a list of `count` rows seen from `offset`. A row for
/// which `always` is true (one that animates, so its height is not `ROW`) is
/// built wherever it is.
pub fn plan(count: usize, offset: f32, always: impl Fn(usize) -> bool) -> Vec<Slot> {
    let total = count as f32 * (ROW + GAP);
    // A stale offset (the list got shorter) must not hide the whole list.
    let offset = offset.min((total - LEAST_VISIBLE).max(0.0)).max(0.0);
    let (from, to) = (offset - BEFORE, offset + AFTER);
    let mut slots = Vec::new();
    let mut run = 0;
    for index in 0..count {
        let top = index as f32 * (ROW + GAP);
        if always(index) || (top + ROW >= from && top <= to) {
            if run > 0 {
                slots.push(Slot::Skip(run));
                run = 0;
            }
            slots.push(Slot::Row(index));
        } else {
            run += 1;
        }
    }
    if run > 0 {
        slots.push(Slot::Skip(run));
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(slots: &[Slot]) -> Vec<usize> {
        slots
            .iter()
            .filter_map(|slot| match slot {
                Slot::Row(index) => Some(*index),
                Slot::Skip(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_short_list_is_built_whole() {
        let slots = plan(30, 0.0, |_| false);
        assert_eq!(built(&slots), (0..30).collect::<Vec<_>>());
        assert!(slots.iter().all(|slot| matches!(slot, Slot::Row(_))));
    }

    #[test]
    fn the_top_of_a_long_list_leaves_the_tail_out() {
        let slots = plan(300, 0.0, |_| false);
        let rows = built(&slots);
        assert_eq!(rows[0], 0);
        assert!(rows.len() < 60);
        assert_eq!(slots.last(), Some(&Slot::Skip(300 - rows.len())));
    }

    #[test]
    fn the_middle_leaves_both_ends_out_and_the_height_is_kept() {
        let offset = 150.0 * (ROW + GAP);
        let slots = plan(300, offset, |_| false);
        let rows = built(&slots);
        assert!(rows.contains(&150) && !rows.contains(&0) && !rows.contains(&299));
        assert!(matches!(slots.first(), Some(Slot::Skip(_))));
        assert!(matches!(slots.last(), Some(Slot::Skip(_))));
        // rows and spacers together, with the gaps between all of them,
        // are as tall as the whole list
        let height: f32 = slots
            .iter()
            .map(|slot| match slot {
                Slot::Row(_) => ROW,
                Slot::Skip(rows) => skipped_height(*rows),
            })
            .sum::<f32>()
            + (slots.len() - 1) as f32 * GAP;
        assert!((height - (300.0 * ROW + 299.0 * GAP)).abs() < 0.01);
    }

    #[test]
    fn an_animating_row_is_always_built() {
        let slots = plan(300, 0.0, |index| index == 250);
        assert!(built(&slots).contains(&250));
    }

    #[test]
    fn an_offset_past_the_end_still_shows_the_end() {
        let slots = plan(10, 50_000.0, |_| false);
        assert_eq!(built(&slots), (0..10).collect::<Vec<_>>());
        let slots = plan(300, 90_000.0, |_| false);
        assert!(built(&slots).contains(&299));
    }
}
