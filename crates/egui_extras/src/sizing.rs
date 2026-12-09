use egui::Rangef;

/// Size hint for table column/strip cell.
#[derive(Clone, Debug, Copy)]
pub enum Size {
    /// Absolute size in points, with a given range of allowed sizes to resize within.
    Absolute { initial: f32, range: Rangef },

    /// Relative size relative to all available space.
    Relative { fraction: f32, range: Rangef },

    /// Multiple remainders each get the same space.
    Remainder { range: Rangef },
}

impl Size {
    /// Exactly this big, with no room for resize.
    pub fn exact(points: f32) -> Self {
        Self::Absolute {
            initial: points,
            range: Rangef::new(points, points),
        }
    }

    /// Initially this big, but can resize.
    pub fn initial(points: f32) -> Self {
        Self::Absolute {
            initial: points,
            range: Rangef::new(0.0, f32::INFINITY),
        }
    }

    /// Relative size relative to all available space. Values must be in range `0.0..=1.0`.
    pub fn relative(fraction: f32) -> Self {
        debug_assert!(
            0.0 <= fraction && fraction <= 1.0,
            "fraction should be in the range [0, 1], but was {fraction}"
        );
        Self::Relative {
            fraction,
            range: Rangef::new(0.0, f32::INFINITY),
        }
    }

    /// Multiple remainders each get the same space.
    pub fn remainder() -> Self {
        Self::Remainder {
            range: Rangef::new(0.0, f32::INFINITY),
        }
    }

    /// Won't shrink below this size (in points).
    #[inline]
    pub fn at_least(mut self, minimum: f32) -> Self {
        self.range_mut().min = minimum;
        self
    }

    /// Won't grow above this size (in points).
    #[inline]
    pub fn at_most(mut self, maximum: f32) -> Self {
        self.range_mut().max = maximum;
        self
    }

    #[inline]
    pub fn with_range(mut self, range: Rangef) -> Self {
        *self.range_mut() = range;
        self
    }

    /// Allowed range of movement (in points), if in a resizable [`Table`](crate::table::Table).
    pub fn range(self) -> Rangef {
        match self {
            Self::Absolute { range, .. }
            | Self::Relative { range, .. }
            | Self::Remainder { range, .. } => range,
        }
    }

    pub fn range_mut(&mut self) -> &mut Rangef {
        match self {
            Self::Absolute { range, .. }
            | Self::Relative { range, .. }
            | Self::Remainder { range, .. } => range,
        }
    }

    #[inline]
    pub fn is_absolute(&self) -> bool {
        matches!(self, Self::Absolute { .. })
    }

    #[inline]
    pub fn is_relative(&self) -> bool {
        matches!(self, Self::Relative { .. })
    }

    #[inline]
    pub fn is_remainder(&self) -> bool {
        matches!(self, Self::Remainder { .. })
    }
}

#[derive(Clone, Default)]
pub struct Sizing {
    pub(crate) sizes: Vec<Size>,
}

impl Sizing {
    pub fn add(&mut self, size: Size) {
        self.sizes.push(size);
    }

    pub fn to_lengths(&self, length: f32, spacing: f32) -> Vec<f32> {
        if self.sizes.is_empty() {
            return vec![];
        }

        let mut num_remainders = 0;
        let sum_non_remainder = self
            .sizes
            .iter()
            .map(|&size| match size {
                Size::Absolute { initial, .. } => initial,
                Size::Relative { fraction, range } => {
                    assert!(
                        0.0 <= fraction && fraction <= 1.0,
                        "fraction should be in the range [0, 1], but was {fraction}"
                    );
                    range.clamp(length * fraction)
                }
                Size::Remainder { .. } => {
                    num_remainders += 1;
                    0.0
                }
            })
            .sum::<f32>()
            + spacing * (self.sizes.len() - 1) as f32;

        let remainder_lengths = if num_remainders == 0 {
            vec![]
        } else {
            let ranges: Vec<Rangef> = self
                .sizes
                .iter()
                .filter_map(|size| match size {
                    Size::Remainder { range } => Some(*range),
                    _ => None,
                })
                .collect();
            distribute_remainder(length - sum_non_remainder, &ranges)
        };

        let mut remainder_index = 0;
        self.sizes
            .iter()
            .map(|&size| match size {
                Size::Absolute { initial, .. } => initial,
                Size::Relative { fraction, range } => range.clamp(length * fraction),
                Size::Remainder { .. } => {
                    let allocated = remainder_lengths[remainder_index];
                    remainder_index += 1;
                    allocated
                }
            })
            .collect()
    }
}

/// Distribute `total` between cells with the given ranges.
///
/// All cells share one "water level": each gets the level clamped to its range,
/// with the level chosen so that the sum is as close to `total` as the ranges
/// allow. Cells that hit a bound are assigned it and the level is raised (for a
/// max) or lowered (for a min) for the rest, so a capped cell does not waste
/// space that another cell could use.
fn distribute_remainder(total: f32, ranges: &[Rangef]) -> Vec<f32> {
    let min_sum: f32 = ranges.iter().map(|range| range.min).sum();
    if total <= min_sum {
        return ranges.iter().map(|range| range.min).collect();
    }
    if ranges.iter().all(|range| range.max.is_finite()) {
        let max_sum: f32 = ranges.iter().map(|range| range.max).sum();
        if total >= max_sum {
            return ranges.iter().map(|range| range.max).collect();
        }
    }

    let mut breakpoints: Vec<f32> = ranges
        .iter()
        .flat_map(|range| [range.min, range.max])
        .filter(|value| value.is_finite())
        .collect();
    breakpoints.sort_by(f32::total_cmp);
    breakpoints.dedup();

    // Cells capped at their max:
    let mut below_count = 0;
    let mut below_sum = 0.0;

    // Cells not yet reached (their min is above the current level):
    let mut above_count = ranges.len();
    let mut above_sum = min_sum;

    let value_at =
        |lambda: f32, below_sum: f32, below_count: usize, above_sum: f32, above_count: usize| {
            let free = ranges.len() - below_count - above_count;
            if free == 0 {
                below_sum + above_sum
            } else {
                below_sum + above_sum + lambda * free as f32
            }
        };

    let mut previous = f32::NEG_INFINITY;
    for &point in &breakpoints {
        let value_previous = value_at(previous, below_sum, below_count, above_sum, above_count);
        let value_point = value_at(point, below_sum, below_count, above_sum, above_count);
        if value_previous <= total && total <= value_point {
            let free = ranges.len() - below_count - above_count;
            let lambda = if free == 0 {
                point
            } else {
                (total - below_sum - above_sum) / free as f32
            };
            return ranges.iter().map(|range| range.clamp(lambda)).collect();
        }

        for &range in ranges {
            if range.min == point {
                above_sum -= range.min;
                above_count -= 1;
            }
        }
        if above_count == 0 {
            above_sum = 0.0;
        }
        for &range in ranges {
            if range.max == point {
                below_sum += range.max;
                below_count += 1;
            }
        }
        previous = point;
    }

    // Past the last breakpoint only cells with an infinite max can be free.
    let free = ranges.len() - below_count - above_count;
    let lambda = if free == 0 {
        f32::INFINITY
    } else {
        (total - below_sum - above_sum) / free as f32
    };
    ranges.iter().map(|range| range.clamp(lambda)).collect()
}

impl From<Vec<Size>> for Sizing {
    fn from(sizes: Vec<Size>) -> Self {
        Self { sizes }
    }
}

#[test]
fn test_sizing() {
    let sizing: Sizing = vec![].into();
    assert_eq!(sizing.to_lengths(50.0, 0.0), Vec::<f32>::new());

    let sizing: Sizing = vec![Size::remainder().at_least(20.0), Size::remainder()].into();
    assert_eq!(sizing.to_lengths(50.0, 0.0), vec![25.0, 25.0]);
    assert_eq!(sizing.to_lengths(30.0, 0.0), vec![20.0, 10.0]);
    assert_eq!(sizing.to_lengths(20.0, 0.0), vec![20.0, 0.0]);
    assert_eq!(sizing.to_lengths(10.0, 0.0), vec![20.0, 0.0]);
    assert_eq!(sizing.to_lengths(20.0, 10.0), vec![20.0, 0.0]);
    assert_eq!(sizing.to_lengths(30.0, 10.0), vec![20.0, 0.0]);
    assert_eq!(sizing.to_lengths(40.0, 10.0), vec![20.0, 10.0]);
    assert_eq!(sizing.to_lengths(110.0, 10.0), vec![50.0, 50.0]);

    let sizing: Sizing = vec![Size::relative(0.5).at_least(10.0), Size::exact(10.0)].into();
    assert_eq!(sizing.to_lengths(50.0, 0.0), vec![25.0, 10.0]);
    assert_eq!(sizing.to_lengths(30.0, 0.0), vec![15.0, 10.0]);
    assert_eq!(sizing.to_lengths(20.0, 0.0), vec![10.0, 10.0]);
    assert_eq!(sizing.to_lengths(10.0, 0.0), vec![10.0, 10.0]);
}

#[test]
fn test_sizing_remainder_at_most() {
    // https://github.com/emilk/egui/issues/4870
    // A capped remainder must not waste space that another remainder could use:
    let sizing: Sizing = vec![Size::remainder().at_most(100.0), Size::remainder()].into();
    assert_eq!(sizing.to_lengths(1000.0, 0.0), vec![100.0, 900.0]);

    let sizing: Sizing = vec![
        Size::remainder().at_most(100.0),
        Size::remainder().at_most(300.0),
        Size::remainder(),
    ]
    .into();
    assert_eq!(sizing.to_lengths(1000.0, 0.0), vec![100.0, 300.0, 600.0]);

    let sizing: Sizing = vec![
        Size::remainder().at_least(200.0).at_most(300.0),
        Size::remainder(),
    ]
    .into();
    assert_eq!(sizing.to_lengths(1000.0, 0.0), vec![300.0, 700.0]);

    // Cells that hit a bound hand their unused space to the others, also when
    // both a minimum and a maximum are involved:
    let sizing: Sizing = vec![
        Size::remainder().at_least(900.0).at_most(950.0),
        Size::remainder().at_most(50.0),
    ]
    .into();
    assert_eq!(sizing.to_lengths(1000.0, 0.0), vec![950.0, 50.0]);

    // If every cell is capped, the leftover space cannot be used:
    let sizing: Sizing = vec![
        Size::remainder().at_most(100.0),
        Size::remainder().at_most(200.0),
    ]
    .into();
    assert_eq!(sizing.to_lengths(1000.0, 0.0), vec![100.0, 200.0]);
}
