//! The provider token Apple asks of every push: a JWT, ES256, naming the
//! key and the team, signed with the team's key.
//!
//! Apple refuses a token older than an hour, and one made again too often,
//! so one is made and used until [`REMADE_AFTER`].

use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::Signer as _;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::DecodePrivateKey as _;

/// How long a token is used before another is made.
pub const REMADE_AFTER: Duration = Duration::from_mins(50);

/// The team's key, and the token made with it last.
pub struct Tokens {
    key: SigningKey,
    key_id: String,
    team_id: String,
    made: Option<(Instant, String)>,
}

impl std::fmt::Debug for Tokens {
    /// Never the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens")
            .field("key_id", &self.key_id)
            .field("team_id", &self.team_id)
            .finish_non_exhaustive()
    }
}

impl Tokens {
    /// Tokens made with the key in `pem`, the `.p8` file's text.
    ///
    /// # Errors
    ///
    /// It is not a P-256 private key.
    pub fn new(pem: &str, key_id: &str, team_id: &str) -> Result<Self, String> {
        let key = SigningKey::from_pkcs8_pem(pem)
            .map_err(|why| format!("the push key does not read: {why}"))?;
        Ok(Self {
            key,
            key_id: key_id.to_owned(),
            team_id: team_id.to_owned(),
            made: None,
        })
    }

    /// The token to send now, `unix` the time in seconds: the last one,
    /// unless it is due to be made again.
    pub fn token(&mut self, now: Instant, unix: u64) -> String {
        if let Some((at, token)) = &self.made
            && now.saturating_duration_since(*at) < REMADE_AFTER
        {
            return token.clone();
        }
        let token = self.made_at(unix);
        self.made = Some((now, token.clone()));
        token
    }

    /// A fresh one: Apple said the last was refused.
    pub fn forget(&mut self) {
        self.made = None;
    }

    fn made_at(&self, unix: u64) -> String {
        let header = serde_json::json!({ "alg": "ES256", "kid": self.key_id });
        let claims = serde_json::json!({ "iss": self.team_id, "iat": unix });
        let signed = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let signature: Signature = self.key.sign(signed.as_bytes());
        format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::VerifyingKey;
    use p256::ecdsa::signature::Verifier as _;
    use p256::pkcs8::EncodePrivateKey as _;

    fn key() -> (String, VerifyingKey) {
        let key = SigningKey::from_slice(&[7u8; 32]).expect("a key");
        let pem = key
            .to_pkcs8_pem(p256::pkcs8::LineEnding::LF)
            .expect("written")
            .to_string();
        (pem, *key.verifying_key())
    }

    /// The token says the key and team, Apple's way, and its signature is
    /// the key's.
    #[test]
    fn a_token_names_the_key_and_team_and_is_signed() {
        let (pem, verifying) = key();
        let mut tokens = Tokens::new(&pem, "KEY", "TEAM").expect("read");
        let token = tokens.token(Instant::now(), 1_700_000_000);
        let parts: Vec<&str> = token.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header = URL_SAFE_NO_PAD.decode(parts[0]).expect("header");
        let claims = URL_SAFE_NO_PAD.decode(parts[1]).expect("claims");
        assert_eq!(header, br#"{"alg":"ES256","kid":"KEY"}"#);
        assert_eq!(claims, br#"{"iat":1700000000,"iss":"TEAM"}"#);
        let signature = URL_SAFE_NO_PAD.decode(parts[2]).expect("signature");
        let signature = Signature::from_slice(&signature).expect("64 bytes");
        let signed = format!("{}.{}", parts[0], parts[1]);
        assert!(verifying.verify(signed.as_bytes(), &signature).is_ok());
    }

    /// One token is used until it is due, then another is made.
    #[test]
    fn a_token_is_kept_until_it_is_due() {
        let (pem, _) = key();
        let mut tokens = Tokens::new(&pem, "KEY", "TEAM").expect("read");
        let start = Instant::now();
        let first = tokens.token(start, 100);
        assert_eq!(tokens.token(start + Duration::from_mins(10), 700), first);
        assert_ne!(tokens.token(start + REMADE_AFTER, 3100), first);
        assert!(Tokens::new("not a key", "KEY", "TEAM").is_err());
    }
}
