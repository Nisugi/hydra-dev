//! Apple's push service: one alert to one phone, over HTTP/2.
//!
//! What Apple is handed says only "Hydra": the alert itself goes sealed,
//! under `sealed`, and `mutable-content` asks the phone to let HydraFE's
//! notification extension open it before the banner shows. A phone that
//! cannot open it shows the words here.

use std::future::Future;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Apple's production host: `TestFlight` and App Store builds.
pub const PRODUCTION: &str = "https://api.push.apple.com";

/// Apple's sandbox host: builds run from Xcode.
pub const SANDBOX: &str = "https://api.sandbox.push.apple.com";

/// The most a push may carry, as Apple counts it.
pub const PAYLOAD_MOST: usize = 4096;

/// How long Apple has to answer.
const TIMEOUT: Duration = Duration::from_secs(15);

/// One alert for one phone, as a desktop sends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    /// The phone's device token, in hex, as the app was given it.
    pub device: String,
    /// The phone runs a build from Xcode: Apple's sandbox.
    #[serde(default)]
    pub sandbox: bool,
    /// The alert, sealed by the desktop: base64.
    pub sealed: String,
    /// Alerts with the same id replace one another on the phone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collapse: Option<String>,
}

impl Note {
    /// Why it cannot be sent as it is, if it cannot.
    #[must_use]
    pub fn refused(&self) -> Option<&'static str> {
        let hex = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex(&self.device) || self.device.len() > 200 {
            return Some("the device token is not one");
        }
        if self
            .collapse
            .as_ref()
            .is_some_and(|id| id.len() > 64 || !id.is_ascii())
        {
            return Some("the collapse id is longer than 64 bytes");
        }
        if payload(&self.sealed).len() > PAYLOAD_MOST {
            return Some("the alert is too long for a push");
        }
        None
    }
}

/// What Apple is handed for `sealed`.
#[must_use]
pub fn payload(sealed: &str) -> String {
    serde_json::json!({
        "aps": {
            "alert": { "title": "Hydra", "body": "A trigger fired." },
            "sound": "default",
            "mutable-content": 1,
        },
        "sealed": sealed,
    })
    .to_string()
}

/// What came of a push.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// Apple took it.
    Taken,
    /// The phone's token is no longer good: the desktop should forget it.
    Gone,
    /// The provider token was refused: made again and tried once more.
    Stale,
    /// Apple refused it, with its status and reason.
    Refused(u16, String),
}

/// What sends a push: Apple, or a double in the tests.
pub trait Apns: Send + Sync + 'static {
    /// Hand `note` to Apple with `token`, the provider token, for `topic`.
    fn send(
        &self,
        note: &Note,
        token: &str,
        topic: &str,
    ) -> impl Future<Output = Result<Sent, String>> + Send;
}

/// Apple itself.
#[derive(Clone, Debug)]
pub struct Apple {
    client: reqwest::Client,
}

impl Apple {
    /// A client for Apple's push service.
    ///
    /// # Errors
    ///
    /// The TLS stack could not be made.
    pub fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .http2_prior_knowledge()
            .timeout(TIMEOUT)
            .build()
            .map_err(|why| why.to_string())?;
        Ok(Self { client })
    }
}

/// Apple's answer for a refusal: its reason.
#[derive(Deserialize)]
struct Reason {
    reason: String,
}

impl Apns for Apple {
    async fn send(&self, note: &Note, token: &str, topic: &str) -> Result<Sent, String> {
        let host = if note.sandbox { SANDBOX } else { PRODUCTION };
        let mut request = self
            .client
            .post(format!("{host}/3/device/{}", note.device))
            .header("authorization", format!("bearer {token}"))
            .header("apns-topic", topic)
            .header("apns-push-type", "alert")
            .header("apns-priority", "10")
            .body(payload(&note.sealed));
        if let Some(id) = &note.collapse {
            request = request.header("apns-collapse-id", id);
        }
        let response = request
            .send()
            .await
            .map_err(|why| why.without_url().to_string())?;
        let status = response.status().as_u16();
        let reason = response
            .bytes()
            .await
            .ok()
            .and_then(|body| serde_json::from_slice::<Reason>(&body).ok())
            .map(|said| said.reason)
            .unwrap_or_default();
        Ok(answered(status, reason))
    }
}

/// Apple's `status` and `reason` as what came of the push.
#[must_use]
pub fn answered(status: u16, reason: String) -> Sent {
    match (status, reason.as_str()) {
        (200, _) => Sent::Taken,
        (410, _) | (400, "BadDeviceToken" | "DeviceTokenNotForTopic") => Sent::Gone,
        (403, "ExpiredProviderToken" | "InvalidProviderToken") => Sent::Stale,
        _ => Sent::Refused(status, reason),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(device: &str, sealed: &str) -> Note {
        Note {
            device: device.to_owned(),
            sandbox: false,
            sealed: sealed.to_owned(),
            collapse: None,
        }
    }

    #[test]
    fn a_note_is_refused_when_apple_would_refuse_it() {
        assert_eq!(note("ab12", "c2VhbGVk").refused(), None);
        assert!(note("", "x").refused().is_some());
        assert!(note("not/hex", "x").refused().is_some());
        assert!(note("ab", &"x".repeat(PAYLOAD_MOST)).refused().is_some());
    }

    #[test]
    fn apples_answers_say_what_came_of_it() {
        assert_eq!(answered(200, String::new()), Sent::Taken);
        assert_eq!(answered(410, "Unregistered".to_owned()), Sent::Gone);
        assert_eq!(answered(400, "BadDeviceToken".to_owned()), Sent::Gone);
        assert_eq!(
            answered(403, "ExpiredProviderToken".to_owned()),
            Sent::Stale
        );
        assert_eq!(
            answered(429, "TooManyRequests".to_owned()),
            Sent::Refused(429, "TooManyRequests".to_owned())
        );
    }

    #[test]
    fn apple_is_handed_hydra_and_the_sealed_alert() {
        let payload: serde_json::Value = serde_json::from_str(&payload("c2VhbGVk")).expect("json");
        assert_eq!(payload["aps"]["mutable-content"], 1);
        assert_eq!(payload["aps"]["alert"]["title"], "Hydra");
        assert_eq!(payload["sealed"], "c2VhbGVk");
    }
}
