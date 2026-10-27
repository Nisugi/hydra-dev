//! How often anyone may ask: a bucket for each key -- a desktop's token, a
//! phone, an address -- that fills at a steady rate up to a burst.

use std::collections::HashMap;
use std::time::Instant;

/// Buckets by key.
#[derive(Debug)]
pub struct Limit {
    /// How many may come at once.
    burst: f64,
    /// How many more each second.
    per_second: f64,
    buckets: HashMap<String, (f64, Instant)>,
}

/// How many buckets are kept before the full ones are let go.
const KEPT_MOST: usize = 10_000;

impl Limit {
    /// `burst` at once, and `per_minute` more each minute.
    #[must_use]
    pub fn new(burst: u32, per_minute: u32) -> Self {
        Self {
            burst: f64::from(burst),
            per_second: f64::from(per_minute) / 60.0,
            buckets: HashMap::new(),
        }
    }

    /// Whether `key` may ask now; counted when it may.
    pub fn take(&mut self, key: &str, now: Instant) -> bool {
        if self.buckets.len() >= KEPT_MOST {
            let (burst, rate) = (self.burst, self.per_second);
            self.buckets.retain(|_, (left, at)| {
                *left + now.saturating_duration_since(*at).as_secs_f64() * rate < burst
            });
        }
        let (left, at) = self
            .buckets
            .entry(key.to_owned())
            .or_insert((self.burst, now));
        *left = (*left + now.saturating_duration_since(*at).as_secs_f64() * self.per_second)
            .min(self.burst);
        *at = now;
        if *left < 1.0 {
            return false;
        }
        *left -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_burst_is_let_through_then_the_rate() {
        let mut limit = Limit::new(3, 60);
        let now = Instant::now();
        assert!((0..3).all(|_| limit.take("a", now)));
        assert!(!limit.take("a", now), "past the burst");
        assert!(limit.take("b", now), "each key its own");
        assert!(
            limit.take("a", now + Duration::from_secs(1)),
            "one a second"
        );
        assert!(!limit.take("a", now + Duration::from_secs(1)));
    }
}
