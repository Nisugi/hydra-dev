//! The `skills` table's footer gives the training points, converted ones
//! among them.

use hydra_model::state::character::skills::training_footer;

#[test]
fn the_footer_gives_the_points_and_the_converted() {
    assert_eq!(
        training_footer("Training Points: 3673 Phy 0 Mnt (2866 Phy converted to Mnt)"),
        Some((3673, 0, 2866))
    );
    assert_eq!(
        training_footer("Training Points: 12 Phy 34 Mnt"),
        Some((12, 34, 0)),
        "none converted"
    );
    assert_eq!(training_footer("Training Points: lots"), None);
    assert_eq!(training_footer("Spell Lists"), None);
}
