//! Hydra updating itself: a newer release looked for on the public releases
//! page, fetched, its signature checked, and put in place of the running
//! program, which is that release from its next start.
//!
//! The release job signs each release's checksums with the release key;
//! Hydra holds the key's public half. A file is put in place only when the
//! signature holds under it, the signature's signed comment names the
//! release, and the file's hash is the one the checksums give it.
//!
//! - `release`: the releases listed, and the newest above this Hydra.
//! - `signed`: the checksums, their signature checked.
//! - `swap`: the new program unpacked and put where the running one is.
//!
//! Hydra updates itself on Windows alone for now: elsewhere
//! [`Releases::look`] finds nothing.

mod release;
mod signed;
mod swap;

use std::path::Path;
use std::time::Duration;

pub use release::Offer;
/// A release's version, and this Hydra's, compared.
pub use semver::Version;
pub use swap::clear_old;

/// The release key's public half: every release's checksums are signed
/// with its secret half.
const KEY: &str = "RWTnP4xymgNChF6vPB59oTv8tc6coKg6Svl9A5P0MtDOB/Enpl70UtLc";

/// The public repository's releases, newest first, as GitHub's API lists
/// them.
const RELEASES: &str = "https://api.github.com/repos/Nisugi/hydra/releases?per_page=30";

/// How long a connection may take to open, and how long the network may go
/// quiet in the middle of an answer, before Hydra gives up on it.
const QUIET: Duration = Duration::from_secs(30);

/// The most a listing, the checksums, their signature and a release file
/// may be: an answer larger than these is no release of Hydra's.
const LISTING_MOST: u64 = 4 * 1024 * 1024;
const SUMS_MOST: u64 = 64 * 1024;
const SIGNATURE_MOST: u64 = 4 * 1024;
const FILE_MOST: u64 = 256 * 1024 * 1024;

/// The release file for this system, and the program inside it.
#[derive(Clone, Copy)]
struct Build {
    file: &'static str,
    program: &'static str,
}

#[cfg(all(windows, target_arch = "x86_64"))]
const BUILD: Option<Build> = Some(Build {
    file: "hydra-windows-x86_64.zip",
    program: "hydra.exe",
});
#[cfg(not(all(windows, target_arch = "x86_64")))]
const BUILD: Option<Build> = None;

/// The public releases, reached over a client of their own.
#[derive(Clone, Debug)]
pub struct Releases {
    client: reqwest::Client,
}

impl Releases {
    /// The releases, reached with a user agent: GitHub's API refuses a
    /// request with none.
    ///
    /// # Errors
    ///
    /// The client could not be made: why.
    pub fn new() -> Result<Self, String> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("hydra/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(QUIET)
            .read_timeout(QUIET)
            .build()
            .map_err(|why| format!("Hydra cannot reach the releases: {why}"))?;
        Ok(Self { client })
    }

    /// The newest release above `own`, this Hydra's version, with a build
    /// for this system and signed checksums: none when there is no such
    /// release, or Hydra does not update itself here.
    ///
    /// # Errors
    ///
    /// The releases could not be listed or read: why.
    pub async fn look(&self, own: &Version) -> Result<Option<Offer>, String> {
        let Some(build) = BUILD else {
            return Ok(None);
        };
        let listing = text(&self.client, RELEASES, LISTING_MOST).await?;
        release::newest(&listing, own, build.file)
    }

    /// Fetch `offer`, check it against its signed checksums, and put its
    /// program in place of `exe`, the program running: from its next start,
    /// Hydra is that release. `progress` is told the bytes of the release
    /// file fetched so far, and how many it has.
    ///
    /// # Errors
    ///
    /// A file could not be fetched, the signature or a hash does not hold,
    /// or the program could not be put in place: why. Nothing is put in
    /// place unless every check held.
    pub async fn fetch(
        &self,
        offer: &Offer,
        exe: &Path,
        progress: impl FnMut(u64, u64),
    ) -> Result<(), String> {
        let Some(build) = BUILD else {
            return Err("Hydra does not update itself on this system".to_owned());
        };
        let sums = text(&self.client, &offer.sums.url, SUMS_MOST).await?;
        let signature = text(&self.client, &offer.signature.url, SIGNATURE_MOST).await?;
        let sums = signed::Sums::checked(&sums, &signature, &offer.tag, KEY)?;
        let file = body(
            &self.client,
            &offer.file.url,
            FILE_MOST,
            offer.file.size,
            progress,
        )
        .await?;
        let exe = exe.to_path_buf();
        tokio::task::spawn_blocking(move || {
            sums.check(build.file, &file)?;
            let program = swap::unpack(&file, build.program)?;
            swap::put_in_place(&exe, &program)
        })
        .await
        .map_err(|why| format!("The update stopped: {why}"))?
    }
}

/// The text at `url`, at most `most` bytes.
async fn text(client: &reqwest::Client, url: &str, most: u64) -> Result<String, String> {
    let bytes = body(client, url, most, 0, |_, _| {}).await?;
    String::from_utf8(bytes).map_err(|_| format!("{url} is not text"))
}

/// The bytes at `url`, at most `most`; `progress` is told the bytes so far
/// and how many the answer has, or `listed` when it does not say.
async fn body(
    client: &reqwest::Client,
    url: &str,
    most: u64,
    listed: u64,
    mut progress: impl FnMut(u64, u64),
) -> Result<Vec<u8>, String> {
    let too_large = || format!("{url} is larger than any release of Hydra's");
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|why| format!("{url}: {why}"))?;
    let total = response.content_length().unwrap_or(listed);
    if total > most {
        return Err(too_large());
    }
    let mut got = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|why| format!("{url}: {why}"))?
    {
        got.extend_from_slice(&chunk);
        let so_far = got.len() as u64;
        if so_far > most {
            return Err(too_large());
        }
        progress(so_far, total);
    }
    Ok(got)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The key Hydra holds is a minisign Ed25519 public key.
    #[test]
    fn the_release_key_is_read() {
        assert!(minisign_verify::PublicKey::from_base64(KEY).is_ok());
    }
}
