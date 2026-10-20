//! A recording's login reward is read whether or not the session is
//! imported for its hunts, and only once a day.

use hydra_ledger::{Ledger, Who};

struct Scratch(std::path::PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const RECORDING: &[u8] = b"<settingsInfo instance='GS3' crc='1'/>\n\
<prompt time=\"1760000000\">&gt;</prompt>\n\
Thank you for logging into GemStone IV for 2 consecutive days!\n\
You have earned the following reward: 1 Random Magical Crystal!  You may use the BOOST command to access this reward!\n\
<prompt time=\"1760000001\">&gt;</prompt>\n";

#[tokio::test]
async fn a_recording_s_reward_is_kept_once_however_often_it_is_read() {
    let dir = std::env::temp_dir().join(format!("hydra-import-rewards-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("logs")).expect("folders");
    let _scratch = Scratch(dir.clone());
    std::fs::write(
        dir.join("logs/GS3_Nerten-2025-10-09_08-53-00-000.bytes"),
        RECORDING,
    )
    .expect("written");
    let ledger = Ledger::open(Ledger::path_in(&dir)).expect("a ledger");
    let paths = [dir.join("logs").display().to_string()];

    for _ in 0..2 {
        let summary = hydra_import::import_into(&ledger, &paths, &mut |_| {})
            .await
            .expect("imported");
        assert_eq!(summary.rewards, 1);
    }
    let rewards = ledger
        .reader()
        .expect("a reader")
        .rewards(&Who::new("Prime", "Nerten"), 10)
        .expect("read");
    assert_eq!(rewards.len(), 1);
    assert_eq!(rewards[0].reward, "1 Random Magical Crystal");
    assert_eq!(rewards[0].streak, Some(2));
    assert_eq!(rewards[0].day, "2025-10-09");
}
