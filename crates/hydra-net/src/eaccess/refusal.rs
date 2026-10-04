//! What an `L\tPROBLEM\t<n>` refusal means, and whether to retry it.
//!
//! Apart from [`super::wire`] because it is a lookup table over one wire
//! value, with no dependency on the rest of the vocabulary.
//!
//! # All four codes are VERIFIED, and three of them must not be retried
//!
//! Their meanings are the ones **Simutronics' own client shows the user**,
//! not inferred from control flow. The retry verdict is the operational half:
//! a blanket retry is wrong for **2** and **3**, which are server-side
//! configuration facts that will not change between attempts, so retrying
//! burns logins to reach the same refusal and delays the real message to the
//! user.

use super::wire::redact;

/// Explain an `L` refusal.
///
/// A function of its own so the explanations are testable without a live
/// login: a reading that cannot be re-checked is one that quietly becomes
/// folklore.
///
/// # The reply is REDACTED before it is quoted
///
/// Both arms quote the raw `L` line, and this string becomes an
/// [`EaccessError`](super::EaccessError) detail -- which `main` prints to
/// stderr and the session writes to its `.log`. The arm that matters is the
/// one for a reply that is **neither** `L\tOK` nor `L\tPROBLEM`: nothing here
/// knows what it carries, and an `L` reply is the one response in the
/// sequence built to carry a `KEY=`. The success line in `handshake.rs` is
/// printed through [`redact`](super::redact), and so is this one, on the path
/// whose premise is that the reply is not the shape expected -- the same
/// reasoning `expect_echo` records for the same exposure.
#[must_use]
pub fn describe_launch_refusal(l: &str) -> String {
    let quoted = redact(l.trim());
    let Some(rest) = l.trim().strip_prefix("L\tPROBLEM") else {
        return format!("launch refused: {quoted}");
    };
    // All four codes are VERIFIED against the meanings Simutronics' own client
    // shows the user. 3 is server-side, not "the character code is not valid
    // on the selected instance"; and the slot count is no help here, since it
    // reflects the account's ENTITLEMENT rather than the selected instance --
    // which any account holding several entitlements makes plain.
    //
    // The retry verdict is the operational point: a blanket retry is wrong
    // for 2 and 3, which are server-side facts that will not change between
    // attempts.
    let detail = match rest.trim_start().split('\t').next().map(str::trim) {
        Some("1") => {
            "the account's access level does not permit playing this instance \
             -- a lapsed or missing subscription -- or the account service \
             timed out. DO NOT RETRY: this is account state, and the fix is a \
             subscription, not another login."
        }
        Some("2") => {
            "the server has no STORM launch entry for this game's \
             configuration. SERVER-SIDE, not an account problem. DO NOT RETRY: \
             it will not change between attempts."
        }
        Some("3") => {
            "the server has no configuration for the selected game. \
             SERVER-SIDE. DO NOT RETRY. Check first that the game code was \
             listed by M, and that G selected the instance you meant -- a \
             rejected G leaves the session pointed at an instance the server \
             cannot launch, which produces exactly this, and NOTHING IN THIS \
             CLIENT VERIFIES IT: the handshake checks each response's command \
             letter, not the code it carries. Byte-diffing the L request is a \
             dead end: its bytes are correct in this failure."
        }
        Some("4") => "the account service failed while assigning the character. RETRY: transient.",
        _ => {
            "unrecognised PROBLEM sub-code. Codes 1-4 are known; a fifth \
             means the server grew one."
        }
    };
    format!("launch refused ({quoted}): {detail}")
}

/// Whether an `L PROBLEM` refusal is worth another attempt.
///
/// # Three of four are fatal, and the fourth is NOT
///
/// "Every launch refusal is fatal" would be wrong. **Not all four sub-codes
/// advise against retrying**, as the messages themselves show:
///
/// | Code | Verdict | Why |
/// |---|---|---|
/// | 1 | fatal | account state -- the fix is a subscription, not a login |
/// | 2 | fatal | server-side, will not change between attempts |
/// | 3 | fatal | server-side, no configuration for the game |
/// | 4 | **transient** | *"the account service failed while assigning the character"* |
///
/// 4 is a service hiccup. Treating it as fatal would strand a session on a
/// failure that a second attempt fixes.
///
/// An unrecognised sub-code is **transient**, the same fail-safe default
/// `EaccessError::fatal` takes: a fifth code the server grew is not something
/// to give up on without evidence.
#[must_use]
pub fn launch_refusal_is_fatal(l: &str) -> bool {
    let Some(rest) = l.trim().strip_prefix("L\tPROBLEM") else {
        // Not a PROBLEM at all -- an unparseable L. Retryable, because nothing
        // here says the account is at fault.
        return false;
    };
    matches!(
        rest.trim_start().split('\t').next().map(str::trim),
        Some("1" | "2" | "3")
    )
}
