//! The experience each level takes, and the level a total has reached.

/// Total experience to attain each level, the index the level, 0 to 100.
pub const LEVEL_TOTALS: [u64; 101] = [
    0, 2500, 5000, 10000, 17500, 27500, 40000, 55000, 72500, 92500, 115_000, 140_000, 167_000,
    197_500, 230_000, 265_000, 302_000, 341_000, 382_000, 425_000, 470_000, 517_000, 566_000,
    617_000, 670_000, 725_000, 781_500, 839_500, 899_000, 960_000, 1_022_500, 1_086_500, 1_152_000,
    1_219_000, 1_287_500, 1_357_500, 1_429_000, 1_502_000, 1_576_500, 1_652_500, 1_730_000,
    1_808_500, 1_888_000, 1_968_500, 2_050_000, 2_132_500, 2_216_000, 2_300_500, 2_386_000,
    2_472_500, 2_560_000, 2_648_000, 2_736_500, 2_825_500, 2_915_000, 3_005_000, 3_095_500,
    3_186_500, 3_278_000, 3_370_000, 3_462_500, 3_555_500, 3_649_000, 3_743_000, 3_837_500,
    3_932_500, 4_028_000, 4_124_000, 4_220_500, 4_317_500, 4_415_000, 4_513_000, 4_611_500,
    4_710_500, 4_810_000, 4_910_000, 5_010_500, 5_111_500, 5_213_000, 5_315_000, 5_417_500,
    5_520_500, 5_624_000, 5_728_000, 5_832_500, 5_937_500, 6_043_000, 6_149_000, 6_255_500,
    6_362_500, 6_470_000, 6_578_000, 6_686_500, 6_795_500, 6_905_000, 7_015_000, 7_125_500,
    7_236_500, 7_348_000, 7_460_000, 7_572_500,
];

/// The level a total has attained; 100 at the cap.
#[must_use]
pub fn level_for(exp: u64) -> usize {
    LEVEL_TOTALS
        .iter()
        .rposition(|&total| exp >= total)
        .unwrap_or(0)
}

/// `level N (X.X% through)`: how far from N to N+1 the total is.
#[must_use]
pub fn label(exp: u64) -> String {
    let level = level_for(exp);
    if level >= 100 {
        return "level 100 (cap)".to_owned();
    }
    let span = LEVEL_TOTALS[level + 1] - LEVEL_TOTALS[level];
    #[allow(clippy::cast_precision_loss)]
    let through = (exp - LEVEL_TOTALS[level]) as f64 * 100.0 / span as f64;
    format!("level {level} ({through:.1}% through)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_read_off_the_table() {
        assert_eq!(level_for(0), 0);
        assert_eq!(level_for(2499), 0);
        assert_eq!(level_for(2500), 1);
        assert_eq!(level_for(7_572_500), 100);
        assert_eq!(level_for(u64::MAX), 100);
        assert_eq!(label(3750), "level 1 (50.0% through)");
        assert_eq!(label(8_000_000), "level 100 (cap)");
    }
}
