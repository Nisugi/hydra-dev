//! A stick read as a direction: eight for walking, four for stepping
//! through interact mode, held until it is let back toward the middle; and
//! as a speed, for scrolling.
//!
//! **A direction needs a firm push and a fair return.** It registers past
//! [`DEFLECT`] of the way out, and is let go only back under [`RELEASE`],
//! so a stick wobbling at the edge of a direction does not step twice.

/// The compass commands, clockwise from north: the walking stick's eight.
pub(crate) const COMPASS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];

/// How far out a stick is pushed before a direction registers.
pub(crate) const DEFLECT: f32 = 0.6;
/// How far back it comes before the direction is let go.
pub(crate) const RELEASE: f32 = 0.35;

/// How far out the stick is: 0 in the middle, 1 at the rim.
#[must_use]
pub(crate) fn magnitude((x, y): (f32, f32)) -> f32 {
    x.hypot(y).min(1.0)
}

/// The stick's angle, 0 up and clockwise, in degrees 0 to 360.
#[must_use]
pub(crate) fn angle((x, y): (f32, f32)) -> f32 {
    x.atan2(y).to_degrees().rem_euclid(360.0)
}

/// Which of `sectors` equal sectors the stick at `(x, y)` (y up) points
/// into, the first centred straight up; `held`, the one it held, kept
/// while the stick is past [`RELEASE`], and a new one only past
/// [`DEFLECT`]. None while the stick is near the middle.
#[must_use]
pub(crate) fn sector(at: (f32, f32), sectors: usize, held: Option<usize>) -> Option<usize> {
    let threshold = if held.is_some() { RELEASE } else { DEFLECT };
    if magnitude(at) < threshold {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "eight sectors or four, and an angle under 360"
    )]
    let width = 360.0 / sectors as f32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an angle under 360 over a sector's width"
    )]
    let at = ((angle(at) + width / 2.0) / width) as usize % sectors;
    Some(at)
}

/// A direction held: the step each new one makes, once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stepper {
    held: Option<usize>,
}

impl Stepper {
    /// The stick at `at` read into `sectors`: a direction newly pushed,
    /// once; none while it is held, or near the middle.
    pub(crate) fn step(&mut self, at: (f32, f32), sectors: usize) -> Option<usize> {
        let now = sector(at, sectors, self.held);
        let new = now.filter(|now| Some(*now) != self.held);
        self.held = now;
        new
    }
}

/// Points scrolled a frame for the stick pushed `y` (up positive), up or
/// down: slow near the middle, fast at the rim; none under a quarter of the
/// way out. Positive scrolls back, to older lines.
#[must_use]
pub(crate) fn scroll(y: f32) -> i32 {
    if y.abs() < 0.25 {
        return 0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "at most forty points a frame"
    )]
    let points = (y.signum() * y * y * 40.0).round() as i32;
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight sectors, north first and clockwise; a push under the
    /// threshold is none.
    #[test]
    fn a_push_points_into_its_sector() {
        assert_eq!(sector((0.0, 1.0), 8, None), Some(0));
        assert_eq!(sector((0.7, 0.7), 8, None), Some(1));
        assert_eq!(sector((1.0, 0.0), 8, None), Some(2));
        assert_eq!(sector((0.0, -1.0), 8, None), Some(4));
        assert_eq!(sector((-1.0, 0.0), 8, None), Some(6));
        assert_eq!(sector((-0.7, 0.7), 8, None), Some(7));
        assert_eq!(sector((0.0, 0.5), 8, None), None, "not far enough");
        assert_eq!(sector((0.0, 0.5), 8, Some(0)), Some(0), "held");
        assert_eq!(sector((1.0, 0.0), 4, None), Some(1));
    }

    /// A direction steps once as it is pushed, not again while held, and
    /// again once let go and pushed anew.
    #[test]
    fn a_direction_steps_once_while_held() {
        let mut stepper = Stepper::default();
        assert_eq!(stepper.step((0.0, 0.9), 8), Some(0));
        assert_eq!(stepper.step((0.0, 0.5), 8), None, "held past the release");
        assert_eq!(stepper.step((0.9, 0.0), 8), Some(2), "another way");
        assert_eq!(stepper.step((0.1, 0.0), 8), None, "let go");
        assert_eq!(stepper.step((0.9, 0.0), 8), Some(2), "pushed again");
    }

    /// Scrolling is none near the middle, and faster further out.
    #[test]
    fn scrolling_quickens_further_out() {
        assert_eq!(scroll(0.2), 0);
        assert_eq!(scroll(0.5), 10);
        assert_eq!(scroll(-1.0), -40);
    }
}
