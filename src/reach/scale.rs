use super::ratio::Ratio;

// The scale anchored_b (R-SCALE): 10 at R = 1/10, 9 at 1/4 and 1 at 1, with a
// straight line between the anchors.
const FIRST_ANCHOR: Ratio = Ratio::new(1, 10);
const SECOND_ANCHOR: Ratio = Ratio::new(1, 4);
const FIRST_SLOPE: Ratio = Ratio::new(20, 3);
const SECOND_SLOPE: Ratio = Ratio::new(32, 3);

/// The D that target_met compares with.
pub(super) const TARGET: Ratio = Ratio::new(9, 1);

/// D for a reach R with 0 ≤ R ≤ 1.
pub(super) fn scale(r: Ratio) -> Ratio {
    if r <= FIRST_ANCHOR {
        Ratio::new(10, 1)
    } else if r <= SECOND_ANCHOR {
        Ratio::new(10, 1) - (r - FIRST_ANCHOR) * FIRST_SLOPE
    } else {
        Ratio::new(9, 1) - (r - SECOND_ANCHOR) * SECOND_SLOPE
    }
}

/// The slope of the scale where R lies, in points per unit of R: 0 up to the
/// first anchor, 20/3 up to the second and 32/3 above it. D rises by slope·x
/// when R falls by x within the segment.
pub fn slope(r: Ratio) -> Ratio {
    if r <= FIRST_ANCHOR {
        Ratio::default()
    } else if r <= SECOND_ANCHOR {
        FIRST_SLOPE
    } else {
        SECOND_SLOPE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // R-SCALE: anchored_b, on both sides of each anchor.
    #[test]
    fn scale_follows_the_anchors() {
        #[rustfmt::skip]
        let cases = [
            ("no reach", Ratio::new(0, 1), "10/1", "10.0", true),
            ("below the first anchor", Ratio::new(1, 20), "10/1", "10.0", true),
            ("at the first anchor", Ratio::new(1, 10), "10/1", "10.0", true),
            ("just above the first anchor", Ratio::new(101, 1000), "1499/150", "9.9", true),
            ("between the first two anchors", Ratio::new(11, 100), "149/15", "9.9", true),
            ("at the second anchor", Ratio::new(1, 4), "9/1", "9.0", true),
            ("just above the second anchor", Ratio::new(251, 1000), "3371/375", "8.9", false),
            ("the hand-calculated tree", Ratio::new(67, 121), "697/121", "5.7", false),
            ("split-measured", Ratio::new(19, 25), "89/25", "3.5", false),
            ("at the last anchor", Ratio::new(1, 1), "1/1", "1.0", false),
        ];
        for (name, r, value, score, target_reached) in cases {
            let d = scale(r);
            assert_eq!((d.exact().as_str(), d.score().as_str()), (value, score), "{name}");
            assert_eq!(d >= TARGET, target_reached, "{name}: reaches the target");
        }
    }

    // The slope of the scale where R lies, on both sides of each anchor.
    #[test]
    fn slope_follows_the_segments() {
        #[rustfmt::skip]
        let cases = [
            ("no reach", Ratio::new(0, 1), "0/1"),
            ("at the first anchor", Ratio::new(1, 10), "0/1"),
            ("just above the first anchor", Ratio::new(101, 1000), "20/3"),
            ("at the second anchor", Ratio::new(1, 4), "20/3"),
            ("just above the second anchor", Ratio::new(251, 1000), "32/3"),
            ("at the last anchor", Ratio::new(1, 1), "32/3"),
        ];
        for (name, r, want) in cases {
            assert_eq!(slope(r).exact(), want, "{name}");
        }
    }
}
