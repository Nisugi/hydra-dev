//! Fetching the skill manager and applying goals to it, over HTTPS.
//!
//! One [`Trainer`] keeps the website's session from the page to the goals
//! applied: the one-time link sets the session's cookie, and the form's
//! post is answered only within it. The website answers a request without a
//! browser's `User-Agent` with a 500, and a form post without a browser's
//! headers may be turned away, so both are sent as a browser sends them.
//! Nothing here is tested against the website: what it reads is
//! ([`super::page`]), and where a fetch landed ([`landed`]).

use std::time::Duration;

use super::goals::SkillGoals;
use super::page::{answer, form, read_page, resolved};

/// The website.
const BASE: &str = "https://www.play.net";

/// A browser's `User-Agent`: without one the link is answered with a 500.
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";

/// How long a request may take.
const TIMEOUT: Duration = Duration::from_secs(20);

/// What applying goals came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applied {
    /// Saved, and the game told.
    Saved,
    /// Saved on the website, but the game could not be told.
    NotTold,
}

/// Whether a fetch of the one-time link that landed at `url` reached the
/// skill manager: the loader means the session never started; the home
/// page, that the link was used or old.
///
/// # Errors
///
/// What went wrong, and what to do.
pub fn landed(url: &str) -> Result<(), String> {
    if url.contains("loader.asp") {
        return Err("the website did not start its session: send GOALS again".to_owned());
    }
    if url.contains("home.asp") {
        return Err("the link was used or old: send GOALS again for a new one".to_owned());
    }
    Ok(())
}

/// The website's session, from the skill manager page to goals applied.
#[derive(Clone, Debug)]
pub struct Trainer {
    client: reqwest::Client,
}

impl Trainer {
    /// A fresh session.
    ///
    /// # Errors
    ///
    /// Why the HTTP client could not be built.
    pub fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .cookie_store(true)
            .redirect(reqwest::redirect::Policy::limited(8))
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .build()
            .map_err(|why| why.to_string())?;
        Ok(Self { client })
    }

    /// The skill manager the one-time `link` opens, read.
    ///
    /// # Errors
    ///
    /// Why it could not be fetched or read.
    pub async fn fetch(&self, link: &str) -> Result<SkillGoals, String> {
        let url = if link.starts_with("http") {
            link.to_owned()
        } else {
            format!("{BASE}{link}")
        };
        let response = self.client.get(&url).send().await.map_err(|why| {
            format!(
                "the skill manager could not be fetched: {}",
                why.without_url()
            )
        })?;
        let at = response.url().to_string();
        let page = response
            .text()
            .await
            .map_err(|why| format!("the skill manager could not be read: {}", why.without_url()))?;
        landed(&at)?;
        read_page(&page, &at)
    }

    /// `goals` applied: the page's form posted with them, and the frame
    /// that tells the game loaded, as a browser would.
    ///
    /// # Errors
    ///
    /// Why they were not saved.
    pub async fn apply(&self, goals: &SkillGoals) -> Result<Applied, String> {
        let action = resolved(&goals.page_url, &goals.action);
        let response = self
            .client
            .post(&action)
            .header("Referer", &goals.page_url)
            .header("Origin", BASE)
            .header(
                "Accept",
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Sec-Fetch-Site", "same-origin")
            .header("Sec-Fetch-Mode", "navigate")
            .header("Sec-Fetch-User", "?1")
            .header("Sec-Fetch-Dest", "document")
            .header("Upgrade-Insecure-Requests", "1")
            .form(&form(goals))
            .send()
            .await
            .map_err(|why| format!("the goals could not be sent: {}", why.without_url()))?;
        let at = response.url().to_string();
        let page = response.text().await.map_err(|why| {
            format!(
                "the website's answer could not be read: {}",
                why.without_url()
            )
        })?;
        let said = answer(&page);
        let mut told = false;
        if let Some(frame) = &said.delivery {
            let url = resolved(&at, frame);
            if let Ok(response) = self
                .client
                .get(&url)
                .header("Referer", &at)
                .header("Sec-Fetch-Dest", "iframe")
                .send()
                .await
            {
                let page = response.text().await.unwrap_or_default();
                told = !page.to_lowercase().contains("unavailable");
            }
        }
        if !said.saved {
            return Err(
                "the website did not say the goals were saved: send GOALS to see what it holds"
                    .to_owned(),
            );
        }
        Ok(if said.game_unavailable && !told {
            Applied::NotTold
        } else {
            Applied::Saved
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fetch_that_landed_elsewhere_says_why() {
        assert_eq!(
            landed("https://www.play.net/gs4/play/cm/skills.asp"),
            Ok(())
        );
        assert!(landed("https://www.play.net/gs4/play/cm/loader.asp?x=1").is_err());
        let old = landed("https://www.play.net/gs4/home.asp").unwrap_err();
        assert!(old.contains("used or old"), "{old}");
    }
}
