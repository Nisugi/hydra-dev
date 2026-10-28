//! The releases as GitHub's API lists them, and the newest of them above
//! this Hydra that it can update itself to.

use semver::Version;
use serde::Deserialize;

/// The checksums every release carries, and their signature.
const SUMS: &str = "SHA256SUMS.txt";
const SIGNATURE: &str = "SHA256SUMS.txt.minisig";

/// A release as listed: only what an update needs of it.
#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    draft: bool,
    html_url: String,
    assets: Vec<ListedFile>,
}

/// A release's file as listed.
#[derive(Deserialize)]
struct ListedFile {
    name: String,
    browser_download_url: String,
    size: u64,
}

/// One file of a release: where it is fetched from, and its size as listed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct File {
    pub(crate) url: String,
    pub(crate) size: u64,
}

/// A release newer than this Hydra, with a build for this system and signed
/// checksums.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// Its version.
    pub version: Version,
    /// Its tag, `v` and the version: the name its checksums are signed
    /// under.
    pub tag: String,
    /// Its page on the releases site, where its notes are.
    pub page: String,
    pub(crate) file: File,
    pub(crate) sums: File,
    pub(crate) signature: File,
}

/// The newest release in `listing`, GitHub's answer, above `own`, with the
/// release file `file` and signed checksums. Drafts are passed over, and so
/// is a release whose tag is no version.
///
/// # Errors
///
/// `listing` is not a list of releases: why.
pub(crate) fn newest(listing: &str, own: &Version, file: &str) -> Result<Option<Offer>, String> {
    let listed: Vec<Listed> = serde_json::from_str(listing)
        .map_err(|why| format!("The releases could not be read: {why}"))?;
    Ok(listed
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| offer(release, file))
        .filter(|offer| offer.version > *own)
        .max_by(|a, b| a.version.cmp(&b.version)))
}

/// The release in `listing`, GitHub's answer, of `own`, this Hydra's
/// version, with the release file `file` and signed checksums: what a
/// program missing beside Hydra is put back from. Drafts are passed over.
///
/// # Errors
///
/// `listing` is not a list of releases: why.
pub(crate) fn exact(listing: &str, own: &Version, file: &str) -> Result<Option<Offer>, String> {
    let listed: Vec<Listed> = serde_json::from_str(listing)
        .map_err(|why| format!("The releases could not be read: {why}"))?;
    Ok(listed
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| offer(release, file))
        .find(|offer| offer.version == *own))
}

/// `release` as an offer, when its tag is a version and it has `file`, the
/// checksums and their signature.
fn offer(release: Listed, file: &str) -> Option<Offer> {
    let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
    let find = |name: &str| {
        release
            .assets
            .iter()
            .find(|listed| listed.name == name)
            .map(|listed| File {
                url: listed.browser_download_url.clone(),
                size: listed.size,
            })
    };
    let (file, sums, signature) = (find(file)?, find(SUMS)?, find(SIGNATURE)?);
    Some(Offer {
        version,
        tag: release.tag_name,
        page: release.html_url,
        file,
        sums,
        signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub's answer for the public repository on 2026-10-12: one release,
    /// v0.1.0-beta.1, made before releases carried a signature.
    const RECORDED: &str = include_str!("../tests/fixtures/releases.json");

    const WINDOWS: &str = "hydra-windows-x86_64.zip";

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    /// The recorded listing with its one release made again for each of
    /// `releases`: a tag, whether it is a draft, and the names of its files,
    /// each the recorded file of its name, or the first recorded file
    /// renamed for a file the release had none of.
    fn listing(releases: &[(&str, bool, &[&str])]) -> String {
        let recorded: Vec<serde_json::Value> = serde_json::from_str(RECORDED).unwrap();
        let files_recorded = recorded[0]["assets"].as_array().unwrap();
        let made: Vec<_> = releases
            .iter()
            .map(|&(tag, draft, files)| {
                let mut release = recorded[0].clone();
                release["tag_name"] = tag.into();
                release["draft"] = draft.into();
                release["assets"] = files
                    .iter()
                    .map(|&name| {
                        let mut file = files_recorded
                            .iter()
                            .find(|file| file["name"] == name)
                            .unwrap_or(&files_recorded[0])
                            .clone();
                        file["name"] = name.into();
                        file["browser_download_url"] = format!("https://x/{tag}/{name}").into();
                        file
                    })
                    .collect();
                release
            })
            .collect();
        serde_json::to_string(&made).unwrap()
    }

    /// Betas come before their release, in order, and a build between two
    /// betas sorts between them: the version a local build takes to be
    /// offered the next beta.
    #[test]
    fn betas_come_before_their_release() {
        let order = [
            "0.1.0-beta.1",
            "0.1.0-beta.1.v2",
            "0.1.0-beta.2",
            "0.1.0-beta.10",
            "0.1.0",
            "0.1.1-beta.1",
        ];
        for pair in order.windows(2) {
            assert!(version(pair[0]) < version(pair[1]), "{pair:?}");
        }
    }

    /// The release on the page now carries no signature, so nothing is
    /// offered, however old the Hydra asking.
    #[test]
    fn the_recorded_release_is_not_offered_unsigned() {
        assert_eq!(newest(RECORDED, &version("0.0.1"), WINDOWS), Ok(None));
    }

    /// The newest release above this one is offered, with its page, its
    /// tag, and the files it is fetched from.
    #[test]
    fn the_newest_signed_release_above_this_one_is_offered() {
        let all: &[&str] = &[WINDOWS, SUMS, SIGNATURE];
        let text = listing(&[
            ("v0.1.0-beta.3", false, all),
            ("v0.1.0-beta.2", false, all),
            ("v0.1.0-beta.1", false, all),
        ]);
        let offer = newest(&text, &version("0.1.0-beta.1"), WINDOWS)
            .unwrap()
            .unwrap();
        assert_eq!(offer.version, version("0.1.0-beta.3"));
        assert_eq!(offer.tag, "v0.1.0-beta.3");
        assert_eq!(
            offer.page,
            "https://github.com/Nisugi/hydra/releases/tag/v0.1.0-beta.1"
        );
        assert_eq!(offer.file.url, format!("https://x/v0.1.0-beta.3/{WINDOWS}"));
        assert_eq!(offer.sums.url, format!("https://x/v0.1.0-beta.3/{SUMS}"));
        assert_eq!(
            offer.signature.url,
            format!("https://x/v0.1.0-beta.3/{SIGNATURE}")
        );
        assert_eq!(offer.file.size, 24_635_040);
    }

    /// A program missing beside Hydra is put back from this Hydra's own
    /// release, not a newer one; a build of no release, or of a draft's,
    /// has none.
    #[test]
    fn this_hydras_own_release_is_found_to_repair_from() {
        let all: &[&str] = &[WINDOWS, SUMS, SIGNATURE];
        let text = listing(&[
            ("v0.1.0-beta.9", true, all),
            ("v0.1.0-beta.8", false, all),
            ("v0.1.0-beta.7", false, all),
        ]);
        let own = exact(&text, &version("0.1.0-beta.8"), WINDOWS)
            .unwrap()
            .unwrap();
        assert_eq!(own.tag, "v0.1.0-beta.8");
        assert_eq!(own.file.url, format!("https://x/v0.1.0-beta.8/{WINDOWS}"));
        assert!(
            exact(&text, &version("0.1.0-beta.9"), WINDOWS)
                .unwrap()
                .is_none()
        );
        assert!(exact(&text, &version("0.2.0"), WINDOWS).unwrap().is_none());
    }

    /// Nothing is offered to the newest Hydra, or to one newer still.
    #[test]
    fn nothing_is_offered_at_or_above_the_newest() {
        let all: &[&str] = &[WINDOWS, SUMS, SIGNATURE];
        let text = listing(&[("v0.1.0-beta.2", false, all)]);
        for own in ["0.1.0-beta.2", "0.1.0"] {
            assert_eq!(newest(&text, &version(own), WINDOWS), Ok(None), "{own}");
        }
    }

    /// A draft, a release without this system's build, one without the
    /// signature and one whose tag is no version are each passed over for
    /// the next that has everything.
    #[test]
    fn a_release_missing_anything_is_passed_over() {
        let all: &[&str] = &[WINDOWS, SUMS, SIGNATURE];
        let text = listing(&[
            ("v0.1.0-beta.6", true, all),
            (
                "v0.1.0-beta.5",
                false,
                &["hydra-linux-x86_64.tar.gz", SUMS, SIGNATURE],
            ),
            ("v0.1.0-beta.4", false, &[WINDOWS, SUMS]),
            ("nightly", false, all),
            ("v0.1.0-beta.3", false, all),
        ]);
        let offer = newest(&text, &version("0.1.0-beta.1"), WINDOWS)
            .unwrap()
            .unwrap();
        assert_eq!(offer.tag, "v0.1.0-beta.3");
    }

    /// An answer that is not a list of releases, such as GitHub's own word
    /// that it is limiting requests, is said as such.
    #[test]
    fn an_answer_not_a_listing_is_an_error() {
        let limited = r#"{"message":"API rate limit exceeded","documentation_url":"https://docs.github.com"}"#;
        assert!(newest(limited, &version("0.1.0"), WINDOWS).is_err());
    }
}
