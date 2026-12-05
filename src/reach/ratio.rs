use std::cmp::Ordering;
use std::ops::{Mul, Sub};

/// An exact non-negative fraction, always reduced. The default is 0.
///
/// The numbers are 128-bit integers, with no big-number library. That is wide
/// enough because the total T is at most `MAX_CODE_LINES`, so T² is below
/// 2⁶²: every term of the model has a numerator of at most T² over the
/// denominator T², the score has a numerator below 2⁶⁸ over 3·T², and a display
/// rule multiplies a numerator by at most 2000. Comparison uses quotients and
/// remainders and cannot overflow, even outside the model's bounds. The other
/// operations require their intermediate values to fit in u128; overflow
/// panics instead of wrapping (also in the release profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    numerator: u128,
    denominator: u128,
}

impl Ratio {
    /// numerator/denominator. It panics when the denominator is 0.
    pub const fn new(numerator: u128, denominator: u128) -> Ratio {
        assert!(denominator != 0, "a fraction has a denominator of at least 1");
        let divisor = gcd(numerator, denominator);
        Ratio { numerator: numerator / divisor, denominator: denominator / divisor }
    }

    /// "n/d", reduced, with d ≥ 1: zero is "0/1" and ten is "10/1".
    pub fn exact(self) -> String {
        format!("{}/{}", self.numerator, self.denominator)
    }

    /// The display rule score: ⌊10·x⌋ with one decimal.
    pub fn score(self) -> String {
        decimals(10 * self.numerator / self.denominator, 1)
    }

    /// The display rule percent: ⌊1000·x + 1/2⌋ with one decimal, so a share
    /// as a percentage rounded half up. It has no percent sign.
    pub fn percent(self) -> String {
        decimals(self.half_up(1000), 1)
    }

    /// The display rule points: ⌊100·x + 1/2⌋ with two decimals.
    pub fn points(self) -> String {
        decimals(self.half_up(100), 2)
    }

    /// ⌊scale·x + 1/2⌋, calculated as ⌊(2·scale·n + d)/(2·d)⌋.
    fn half_up(self, scale: u128) -> u128 {
        (2 * scale * self.numerator + self.denominator) / (2 * self.denominator)
    }
}

/// Writes q as q div 10^digits, a point, and q mod 10^digits with that many
/// digits.
fn decimals(q: u128, digits: usize) -> String {
    let unit = 10u128.pow(digits as u32);
    format!("{}.{:0digits$}", q / unit, q % unit)
}

/// The greatest common divisor; `gcd(0, b)` is b.
const fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Default for Ratio {
    fn default() -> Ratio {
        Ratio::new(0, 1)
    }
}

impl Ord for Ratio {
    fn cmp(&self, other: &Ratio) -> Ordering {
        let (mut a, mut b) = (self.numerator, self.denominator);
        let (mut c, mut d) = (other.numerator, other.denominator);
        let mut reversed = false;
        loop {
            let order = (a / b).cmp(&(c / d));
            if order != Ordering::Equal {
                return if reversed { order.reverse() } else { order };
            }
            let (r, s) = (a % b, c % d);
            if r == 0 || s == 0 {
                let order = r.cmp(&s);
                return if reversed { order.reverse() } else { order };
            }
            // Equal integer parts: compare reciprocal fractional parts,
            // reversing the ordering. Euclidean remainders ensure termination.
            (a, b, c, d) = (b, r, d, s);
            reversed = !reversed;
        }
    }
}

impl PartialOrd for Ratio {
    fn partial_cmp(&self, other: &Ratio) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Mul for Ratio {
    type Output = Ratio;

    /// self·other, exact.
    fn mul(self, other: Ratio) -> Ratio {
        Ratio::new(self.numerator * other.numerator, self.denominator * other.denominator)
    }
}

impl Sub for Ratio {
    type Output = Ratio;

    /// self − other, exact. It panics when other is the greater: a Ratio is
    /// never negative.
    fn sub(self, other: Ratio) -> Ratio {
        Ratio::new(
            self.numerator * other.denominator - other.numerator * self.denominator,
            self.denominator * other.denominator,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_is_a_reduced_fraction() {
        for (n, d, want) in [
            (0, 1, "0/1"),
            (0, 7, "0/1"),
            (10, 1, "10/1"),
            (20, 2, "10/1"),
            (6, 8, "3/4"),
            (67, 121, "67/121"),
            (2147483646, 4611686014132420609, "2147483646/4611686014132420609"),
        ] {
            assert_eq!(Ratio::new(n, d).exact(), want, "{n}/{d}");
        }
        assert_eq!(Ratio::default().exact(), "0/1");
    }

    // The rule score: floor to one decimal.
    #[test]
    fn score_display_rounds_down() {
        for (n, d, want) in [
            (697, 121, "5.7"),
            (10, 1, "10.0"),
            (9, 1, "9.0"),
            (1, 1, "1.0"),
            (0, 1, "0.0"),
            (99, 10, "9.9"),
            (999, 100, "9.9"),
            (9999999, 1000000, "9.9"),
            (56051, 10000, "5.6"),
            (89, 25, "3.5"),
            (1, 10, "0.1"),
            (99, 1000, "0.0"),
            (1499, 150, "9.9"),
            (631844195, 112770162, "5.6"),
        ] {
            assert_eq!(Ratio::new(n, d).score(), want, "{n}/{d}");
        }
    }

    // The rule percent: percent with one decimal, half up, without a percent sign.
    #[test]
    fn percent_display_rounds_half_up() {
        for (n, d, want) in [
            (67, 121, "55.4"),
            (45, 121, "37.2"),
            (2, 11, "18.2"),
            (1, 1, "100.0"),
            (0, 1, "0.0"),
            (1, 8, "12.5"),
            (1, 2000, "0.1"),
            (1, 2001, "0.0"),
            (1, 1600, "0.1"),
            (3, 8000, "0.0"),
            (683807695, 1202881728, "56.8"),
            (9995, 10000, "100.0"),
            (19989, 20000, "99.9"),
            (1999, 2000, "100.0"),
        ] {
            assert_eq!(Ratio::new(n, d).percent(), want, "{n}/{d}");
        }
    }

    // The rule points: two decimals, half up.
    #[test]
    fn points_display_rounds_half_up_to_two_decimals() {
        for (n, d, want) in [
            (512, 121, "4.23"),
            (384, 121, "3.17"),
            (128, 121, "1.06"),
            (32, 3, "10.67"),
            (20, 3, "6.67"),
            (0, 1, "0.00"),
            (5, 1, "5.00"),
            (3, 100, "0.03"),
            (101, 100, "1.01"),
            (1, 10, "0.10"),
            (1, 200, "0.01"),
            (1, 201, "0.00"),
            (199, 200, "1.00"),
        ] {
            assert_eq!(Ratio::new(n, d).points(), want, "{n}/{d}");
        }
    }

    #[test]
    fn ratios_compare_by_value() {
        for (a, b, want) in [
            (Ratio::new(1, 3), Ratio::new(1, 2), Ordering::Less),
            (Ratio::new(2, 4), Ratio::new(1, 2), Ordering::Equal),
            (Ratio::new(3, 4), Ratio::new(2, 3), Ordering::Greater),
            (Ratio::default(), Ratio::new(0, 5), Ordering::Equal),
            (Ratio::default(), Ratio::new(1, 5), Ordering::Less),
        ] {
            assert_eq!(a.cmp(&b), want, "{} cmp {}", a.exact(), b.exact());
            assert_eq!(a == b, want == Ordering::Equal, "{} == {}", a.exact(), b.exact());
        }
    }

    // The largest fractions of the model compare without overflow: two
    // reduced fractions over T² with T = 2³¹ − 1.
    #[test]
    fn largest_fractions_compare_without_overflow() {
        let t2 = 2147483647 * 2147483647;
        let (less, more) = (Ratio::new(t2 - 2, t2), Ratio::new(t2 - 1, t2));
        assert_eq!(less.cmp(&more), Ordering::Less);
        assert_eq!(more.cmp(&less), Ordering::Greater);
    }

    #[test]
    fn scores_at_the_line_limit_compare_without_overflow() {
        use crate::reach::{GraphStatus, Input, Node, measure};
        let score = |weights: [u64; 4]| {
            measure(&Input {
                status: GraphStatus::Complete,
                tolerated: false,
                nodes: weights
                    .into_iter()
                    .enumerate()
                    .map(|(i, weight)| Node { id: i.to_string(), weight, transitive_importers: 0 })
                    .collect(),
                edges: vec![],
            })
            .unwrap()
            .value
            .unwrap()
        };
        let a = score([536870910, 536870912, 536870912, 536870913]);
        let b = score([536870911, 536870912, 536870912, 536870912]);
        assert_eq!(a.exact(), "124515522381575356291/13835058042397261827");
        assert_eq!(a.cmp(&a), Ordering::Equal);
        assert_eq!(a.cmp(&b), Ordering::Less);
        assert_eq!(b.cmp(&a), Ordering::Greater);
        // The comparison also supports every value the public constructor accepts.
        assert!(Ratio::new(u128::MAX, 2) > Ratio::new(u128::MAX, 3));
        assert!(Ratio::new(1, u128::MAX) < Ratio::new(1, u128::MAX - 1));
    }

    // A Ratio never has a zero denominator. A negative number is not a u128.
    #[test]
    #[should_panic(expected = "denominator")]
    fn zero_denominator_is_rejected() {
        let zero = std::hint::black_box(0);
        Ratio::new(1, zero);
    }

    #[test]
    #[should_panic(expected = "denominator")]
    fn zero_over_zero_is_rejected() {
        let zero = std::hint::black_box(0);
        Ratio::new(zero, zero);
    }

    // A term times the slope of the scale is exact and reduced.
    #[test]
    fn product_is_exact() {
        for (a, b, want) in [
            (Ratio::new(36, 121), Ratio::new(32, 3), "384/121"),
            (Ratio::new(12, 121), Ratio::new(32, 3), "128/121"),
            (Ratio::new(1, 3), Ratio::new(0, 1), "0/1"),
            (Ratio::default(), Ratio::new(20, 3), "0/1"),
            (Ratio::new(3, 20), Ratio::new(20, 3), "1/1"),
        ] {
            assert_eq!((a * b).exact(), want, "{} · {}", a.exact(), b.exact());
        }
    }

    #[test]
    fn difference_is_exact() {
        for (a, b, want) in [
            (Ratio::new(67, 121), Ratio::new(1, 4), "147/484"),
            (Ratio::new(1, 2), Ratio::new(1, 3), "1/6"),
            (Ratio::new(3, 4), Ratio::new(3, 4), "0/1"),
            (Ratio::new(9, 1), Ratio::default(), "9/1"),
        ] {
            assert_eq!((a - b).exact(), want, "{} − {}", a.exact(), b.exact());
        }
    }

    #[test]
    #[should_panic(expected = "overflow")]
    fn difference_below_zero_is_rejected() {
        let _ = Ratio::new(1, 3) - Ratio::new(1, 2);
    }
}
