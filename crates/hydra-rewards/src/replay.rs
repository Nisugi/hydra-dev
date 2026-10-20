//! A recording's rewards: the wire's bytes through the parser, the lines
//! through a watcher, each reward stamped by the prompt that closed its chunk.

use hydra_ledger::{Reward, Stamp, Who};
use hydra_protocol::{Frame, Parser};

use crate::watcher::{Heard, Watcher};

/// The words a recording must hold for it to hold a reward at all; a
/// recording without them is not parsed.
const MARK: &[u8] = b"earned the following reward";

/// Every login reward `bytes` holds, as `who`'s, in the order told. A reward
/// told before any prompt has no time and is left out.
#[must_use]
pub fn rewards(bytes: &[u8], who: &Who) -> Vec<Reward> {
    if !bytes.windows(MARK.len()).any(|w| w == MARK) {
        return Vec::new();
    }
    let mut parser = Parser::new();
    let mut watcher = Watcher::new();
    let mut waiting: Vec<Heard> = Vec::new();
    let mut found = Vec::new();
    // The same reads a live session made, so lines split across them take
    // the same path they did.
    for chunk in bytes.chunks(4096).map(Some).chain(std::iter::once(None)) {
        let frames = match chunk {
            Some(chunk) => parser.push_bytes(chunk),
            None => parser.finish(),
        };
        for frame in frames {
            match &frame {
                Frame::Text(text) => waiting.extend(watcher.hear(text)),
                Frame::Prompt { time, .. } => {
                    if let Ok(at) = time.parse::<i64>() {
                        let stamp = Stamp {
                            at,
                            game_time: None,
                        };
                        found.extend(waiting.drain(..).map(|heard| heard.at(who, stamp)));
                    }
                }
                _ => {}
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_s_reward_is_stamped_by_its_prompt() {
        let bytes = b"<prompt time=\"1760000000\">&gt;</prompt>\n\
Thank you for logging into GemStone IV!\n\
You have earned the following reward: 500 fame!\n\
<prompt time=\"1760000001\">&gt;</prompt>\n";
        let who = Who::new("prime", "Peteriath");
        let found = rewards(bytes, &who);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].stamp.at, 1_760_000_001);
        assert_eq!(found[0].reward, "500 fame");
        assert_eq!(found[0].streak, None);
        // 1760000001 is 2025-10-09 08:53:21Z, the 9th Eastern.
        assert_eq!(found[0].day, "2025-10-09");
    }

    #[test]
    fn a_recording_without_one_yields_none() {
        let who = Who::new("prime", "Peteriath");
        assert!(rewards(b"<prompt time=\"1\">&gt;</prompt>\nhello\n", &who).is_empty());
    }
}
