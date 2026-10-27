//! The store, over HTTPS: sign in and claim the month's Simucoins.
//!
//! The store's sign-in is a form with a request-verification token: the
//! page is fetched for the token and its cookie, the account and password
//! are posted with it, and the page it lands on says whether the month's
//! bonus is waiting. It is claimed by posting the game's family. Signing in
//! takes nothing from the game: a character playing is not disturbed.
//!
//! Nothing here is tested against the store: what it reads is
//! ([`super::page`]).

use std::time::Duration;

use super::page::{self, Page};

/// The store.
const BASE: &str = "https://store.play.net";

/// A browser's `User-Agent`: the website turns a bare client away.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// How long a request may take.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Which store an account's bonus is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// Gemstone IV: `GS3`, `GST`, `GSX`, `GSF`.
    Gs,
    /// Dragonrealms: `DR`, `DRT`, `DRX`, `DRF`.
    Dr,
}

impl Family {
    /// The family a game code is in; `None` for a code that is neither.
    #[must_use]
    pub fn of(game_code: &str) -> Option<Self> {
        let code = game_code.to_ascii_uppercase();
        if code.starts_with("GS") {
            Some(Self::Gs)
        } else if code.starts_with("DR") {
            Some(Self::Dr)
        } else {
            None
        }
    }

    /// As the store's own pages and form spell it, capitals.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Gs => "GS",
            Self::Dr => "DR",
        }
    }

    fn path(self) -> &'static str {
        match self {
            Self::Gs => "gs",
            Self::Dr => "dr",
        }
    }
}

/// What a visit to the store came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    /// Whether this visit claimed the bonus.
    pub claimed: bool,
    /// What the store said of it: the claim, or when the next is.
    pub message: String,
    /// The balance it showed.
    pub balance: String,
    /// After a claim, what the store then said of the next bonus, if the
    /// page said.
    pub next_message: Option<String>,
}

/// Why a visit failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// In words.
    pub why: String,
    /// The store did not take the password: not to be tried again soon.
    pub refused: bool,
}

fn failed(why: impl Into<String>) -> Failure {
    Failure {
        why: why.into(),
        refused: false,
    }
}

/// Sign `account` in to the store of `family` and claim the bonus if it is
/// waiting.
///
/// # Errors
///
/// Why the store could not be reached or read, or did not take the password.
pub async fn visit(account: &str, password: &str, family: Family) -> Result<Visit, Failure> {
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .redirect(reqwest::redirect::Policy::limited(8))
        .user_agent(USER_AGENT)
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| failed(e.to_string()))?;
    let sign_in = format!(
        "{BASE}/Account/SignIn?returnURL=%2Fstore%2Fpurchase%2F{}",
        family.path()
    );
    let html = fetch(&client, &sign_in).await?;
    let token = page::token(&html).ok_or_else(|| failed("the store's sign-in has no token"))?;
    let response = client
        .post(&sign_in)
        .form(&[
            ("UserName", account),
            ("Password", password),
            ("__RequestVerificationToken", token.as_str()),
        ])
        .send()
        .await
        .map_err(|e| failed(format!("sign-in: {}", e.without_url())))?;
    let html = text(response).await?;
    let signed = page::read(&html);
    if !page::signed_in(&signed, account) {
        return Err(Failure {
            why: if page::asks_to_sign_in(&signed) {
                format!("{account}: the store did not take the password")
            } else {
                format!("{account}: the store's sign-in came to nothing")
            },
            refused: page::asks_to_sign_in(&signed),
        });
    }
    // Taken for the month, or never offered (an account with no
    // subscription has no bonus): nothing to claim, and nothing is posted.
    if page::is_waiting(&signed.message) || !page::offers_claim(&html) {
        return Ok(Visit {
            claimed: false,
            message: signed.message,
            balance: signed.balance,
            next_message: None,
        });
    }
    let response = client
        .post(format!("{BASE}/Store/ClaimReward"))
        .header("Referer", &sign_in)
        .header("Origin", BASE)
        .form(&[("game", family.code())])
        .send()
        .await
        .map_err(|e| failed(format!("claim: {}", e.without_url())))?;
    let claim: Page = page::read(&text(response).await?);
    if !page::is_claimed(&claim.message) {
        return Err(failed(format!(
            "{account}: the store answered the claim with `{}`",
            claim.message
        )));
    }
    // The purchase page again says when the next one is.
    let next_message = fetch(&client, &format!("{BASE}/store/purchase/{}", family.path()))
        .await
        .ok()
        .map(|html| page::read(&html).message)
        .filter(|message| page::is_waiting(message));
    Ok(Visit {
        claimed: true,
        message: claim.message,
        balance: claim.balance,
        next_message,
    })
}

async fn fetch(client: &reqwest::Client, url: &str) -> Result<String, Failure> {
    let response = client.get(url).send().await.map_err(|e| {
        failed(format!(
            "the store could not be reached: {}",
            e.without_url()
        ))
    })?;
    text(response).await
}

async fn text(response: reqwest::Response) -> Result<String, Failure> {
    response
        .text()
        .await
        .map_err(|e| failed(format!("the store could not be read: {}", e.without_url())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_is_in_its_family() {
        assert_eq!(Family::of("GS3"), Some(Family::Gs));
        assert_eq!(Family::of("gsf"), Some(Family::Gs));
        assert_eq!(Family::of("DRX"), Some(Family::Dr));
        assert_eq!(Family::of("XX"), None);
        assert_eq!(Family::Gs.code(), "GS");
    }
}
