//! Sizing for a definite inline size and single-column item contributions.

use op_css::{GridTrack, LengthPercentage};

const MAX_COLUMNS: usize = 32;

struct Column {
    width: f64,
    preferred: Option<f64>,
    fraction: f64,
}

/// Input contributions are outer (min-content, max-content) widths for
/// each track. Percentages use the content box before removing gaps.
pub(super) fn size_columns(
    tracks: &[GridTrack],
    contributions: &[(i32, i32)],
    available: i32,
    gap: i32,
    stretch_auto: bool,
) -> Vec<i32> {
    let available = available.max(0);
    let mut columns = Vec::with_capacity(tracks.len().min(MAX_COLUMNS));
    for (index, &track) in tracks.iter().take(MAX_COLUMNS).enumerate() {
        let (min, max) = contributions.get(index).copied().unwrap_or_default();
        let min = f64::from(min.max(0));
        let max = f64::from(max).max(min);
        let (width, preferred, fraction) = match track {
            GridTrack::Length(value) => (length(value, available), None, 0.0),
            GridTrack::MinContent => (min, None, 0.0),
            GridTrack::MaxContent => (max, None, 0.0),
            GridTrack::Auto => (min, Some(max), 0.0),
            GridTrack::Fr(fr) => (min, None, fr),
            GridTrack::MinMax(value, fr) => (length(value, available), None, fr),
        };
        columns.push(Column {
            width,
            preferred,
            fraction: if fraction.is_finite() {
                f64::from(fraction.max(0.0))
            } else {
                0.0
            },
        });
    }

    let gaps = f64::from(gap.max(0)) * columns.len().saturating_sub(1) as f64;
    let space = f64::from(available) - gaps;
    let free = space - columns.iter().map(|column| column.width).sum::<f64>();
    if free > 0.0 {
        let remaining = grow_auto_columns(&mut columns, free);
        if columns.iter().any(|column| column.fraction > 0.0) {
            expand_fractions(&mut columns, space);
        } else if stretch_auto {
            // Normal justification stretches only auto tracks.
            let count = columns
                .iter()
                .filter(|column| column.preferred.is_some())
                .count();
            if count > 0 {
                for column in columns
                    .iter_mut()
                    .filter(|column| column.preferred.is_some())
                {
                    column.width += remaining / count as f64;
                }
            }
        }
    }

    // Round shared edges instead of individual widths. Oversized minima
    // may overflow, and a total of less than 1fr can leave unused space.
    let mut edge = 0.0;
    let mut previous = 0i64;
    columns
        .into_iter()
        .map(|column| {
            edge += column.width;
            let next = edge.round() as i64;
            let width = next - previous;
            previous = next;
            width.clamp(0, i64::from(i32::MAX)) as i32
        })
        .collect()
}

fn length(value: LengthPercentage, available: i32) -> f64 {
    // Keep fractional percentages until edge rounding (two 50% columns
    // in 101px must still occupy 101px). Use flow's normal size bound.
    let pixels = match value {
        LengthPercentage::Px(px) => f64::from(px),
        LengthPercentage::Percent(p) => f64::from(p) * f64::from(available),
        LengthPercentage::Calc { px, percent } => {
            f64::from(px) + f64::from(percent) * f64::from(available)
        }
    };
    if pixels.is_nan() {
        0.0
    } else {
        pixels.clamp(0.0, 1_000_000.0)
    }
}

fn grow_auto_columns(columns: &mut [Column], mut free: f64) -> f64 {
    // Each pass reaches at least one preferred width or uses all free space.
    for _ in 0..columns.len() {
        let count = columns
            .iter()
            .filter(|c| c.preferred.is_some_and(|max| max > c.width))
            .count();
        if count == 0 || free <= 0.0 {
            break;
        }
        let share = free / count as f64;
        for column in columns.iter_mut() {
            if let Some(max) = column.preferred {
                let growth = share.min(max - column.width);
                column.width += growth;
                free -= growth;
            }
        }
    }
    free.max(0.0)
}

fn expand_fractions(columns: &mut [Column], space: f64) {
    // Flex factors divide the entire flexible space, not just the space
    // left above their minima. Freeze undersized tracks and try again.
    for _ in 0..columns.len() {
        let mut remaining = space;
        let mut factors = 0.0f64;
        for column in columns.iter() {
            if column.fraction > 0.0 {
                factors += column.fraction;
            } else {
                remaining -= column.width;
            }
        }
        let unit = remaining / factors.max(1.0);
        let mut froze = false;
        for column in columns.iter_mut() {
            if column.fraction > 0.0 && column.fraction * unit < column.width {
                column.fraction = 0.0;
                froze = true;
            }
        }
        if !froze {
            for column in columns.iter_mut().filter(|c| c.fraction > 0.0) {
                column.width = column.fraction * unit;
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use GridTrack::*;
    use LengthPercentage::{Percent, Px};

    fn size_columns(
        tracks: &[GridTrack],
        contributions: &[(i32, i32)],
        available: i32,
        gap: i32,
    ) -> Vec<i32> {
        super::size_columns(tracks, contributions, available, gap, true)
    }

    #[test]
    fn header_keeps_three_intrinsic_columns_and_a_flexible_middle() {
        let tracks = [MinContent, Fr(1.0), MinContent, MinContent];
        let content = [(140, 180), (60, 200), (24, 48), (36, 90)];
        assert_eq!(size_columns(&tracks, &content, 760, 20), [140, 500, 24, 36]);
        assert_eq!(size_columns(&tracks, &content, 250, 20), [140, 60, 24, 36]);
    }

    #[test]
    fn percentages_use_the_full_content_box_and_round_shared_edges() {
        let tracks = [Length(Px(12.0)), Length(Percent(0.25)), MaxContent, Fr(1.0)];
        let content = [(70, 90), (80, 90), (12, 38), (8, 30)];
        assert_eq!(size_columns(&tracks, &content, 200, 8), [12, 50, 38, 76]);
        assert_eq!(
            size_columns(&[Length(Percent(0.5)); 2], &[], 101, 0),
            [51, 50]
        );
        assert_eq!(size_columns(&[Fr(1.0); 3], &[], 104, 2), [33, 34, 33]);
    }

    #[test]
    fn auto_columns_grow_to_preferred_sizes_then_stretch_without_flex() {
        let content = [(10, 20), (10, 100), (20, 200)];
        let mixed = [Auto, Auto, Fr(1.0)];
        assert_eq!(size_columns(&mixed, &content, 100, 0), [20, 60, 20]);
        assert_eq!(size_columns(&mixed, &content, 200, 0), [20, 100, 80]);
        assert_eq!(size_columns(&[Auto, Auto], &content, 168, 8), [40, 120]);
        assert_eq!(
            super::size_columns(&[Auto, Auto], &content, 168, 8, false),
            [20, 100]
        );
    }

    #[test]
    fn fractions_freeze_at_intrinsic_or_explicit_floors_and_redistribute() {
        let content = [(80, 100), (70, 90), (10, 10)];
        assert_eq!(size_columns(&[Fr(1.0); 3], &content, 180, 0), [80, 70, 30]);
        let tracks = [MinMax(Px(0.0), 1.0), MinMax(Percent(0.5), 1.0), Fr(2.0)];
        assert_eq!(size_columns(&tracks, &content, 180, 0), [30, 90, 60]);
        assert_eq!(size_columns(&[Fr(0.25), Fr(0.5)], &[], 120, 0), [30, 60]);
        assert_eq!(
            size_columns(&[Fr(1.0), Fr(0.5)], &content, 180, 0),
            [110, 70]
        );
    }

    #[test]
    fn extreme_gaps_and_minima_never_wrap_or_produce_negative_tracks() {
        assert_eq!(size_columns(&[], &[], 0, 0), []);
        assert_eq!(
            size_columns(
                &[Auto, MaxContent, Fr(1.0)],
                &[(i32::MAX, 0); 3],
                i32::MAX,
                i32::MAX
            ),
            [i32::MAX; 3]
        );
        assert_eq!(
            size_columns(&[Auto, Fr(1.0)], &[(-2, -4)], -10, -20),
            [0, 0]
        );
    }
}
