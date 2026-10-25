//! Push to phone: a trigger's alert sent to each phone paired for it, as a
//! banner from HydraFE, through the push relay (`hydra-push`).
//!
//! **Pairing.** A phone already paired with the page says its device token,
//! whether it is a build run from Xcode (Apple's sandbox), a name, and a
//! sealing key it made. The desktop keeps them in `push.json` in the data
//! folder, with its own id, the one the phone knows it by, and its token
//! from the relay, asked for the first time a phone pairs.
//!
//! **Sealing.** Each alert is sealed for its phone with that phone's key,
//! ChaCha20-Poly1305, laid out as Apple's `CryptoKit` lays a sealed box: a
//! 12-byte nonce, the ciphertext, the 16-byte tag, as base64. The relay and
//! Apple see only that. The app opens it on the phone and shows the title
//! and text, and a tap opens this desktop on the character.
//!
//! **Sending** is a task of its own, never waited on: a relay down or slow
//! holds no character up. A phone whose token Apple says is gone is
//! forgotten; a desktop token the relay no longer knows is asked for again,
//! once, however many pushes found it so (`desktop_token`). An alert is
//! cut to fit a push before it is sealed ([`fitted`]).
//!
//! **Forgetting.** A page pairs its phone each time it connects, so a phone
//! forgotten by `.push forget` is remembered by its key, and its pairing
//! turned away until `.push allow` takes it again.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead as _, KeyInit as _};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde::{Deserialize, Serialize};

/// The file, in the data folder.
pub const FILE: &str = "push.json";

/// The relay used when `push.json` names none.
pub const RELAY: &str = "https://blue-tracker.gs-game.uk/hydra-push";

/// How long the relay has to answer.
const TIMEOUT: Duration = Duration::from_secs(15);

/// How many phones may be paired for push.
pub const PHONES_MOST: usize = 8;

/// What `push.json` keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The relay, when not [`RELAY`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<String>,
    /// This desktop's token from the relay, once asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// This desktop's id, as its phones know it: made the first time a
    /// phone pairs.
    #[serde(default)]
    pub desktop: String,
    /// The phones paired for push.
    #[serde(default)]
    pub phones: Vec<Phone>,
    /// The phones forgotten by the player: their pairing turned away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub forgotten: Vec<Forgotten>,
}

/// A phone the player forgot, by its key: a page on it pairs as it connects,
/// and is turned away.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forgotten {
    /// What the phone called itself.
    pub name: String,
    /// Its sealing key.
    pub key: String,
}

/// The most a push's title is, in bytes.
pub const TITLE_MOST: usize = 100;

/// The most a push's text is, in bytes: four lines of a banner, and well
/// inside Apple's 4096 bytes once sealed.
pub const BODY_MOST: usize = 1500;

/// One phone paired for push.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    /// What the phone calls itself.
    pub name: String,
    /// Its device token from Apple, hex.
    pub device: String,
    /// A build run from Xcode: Apple's sandbox.
    #[serde(default)]
    pub sandbox: bool,
    /// Its sealing key: 32 bytes, base64.
    pub key: String,
    /// When it paired, seconds since the epoch.
    #[serde(default)]
    pub added: u64,
}

/// What a phone is shown, sealed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alert {
    /// The banner's title.
    pub title: String,
    /// The banner's text.
    pub body: String,
    /// The character whose trigger it was.
    pub character: String,
    /// Its game's code: `GS3`.
    pub game: String,
    /// This desktop's id, for the tap to open.
    pub desktop: String,
}

/// One read-and-write of `push.json` at a time.
static FILE_LOCK: Mutex<()> = Mutex::new(());

fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// What `push.json` in `data` keeps; nothing, when there is none or it does
/// not read.
#[must_use]
pub fn read(data: &Path) -> Kept {
    std::fs::read_to_string(path(data))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write(data: &Path, kept: &Kept) -> Result<(), String> {
    let text = serde_json::to_string_pretty(kept).map_err(|why| why.to_string())?;
    hydra_session::store::save_bytes(data, &path(data), text.as_bytes())
        .map_err(|why| format!("{}: {why}", path(data).display()))
}

/// `push.json` changed by `change`, read and written under one lock.
fn change<T>(data: &Path, change: impl FnOnce(&mut Kept) -> T) -> Result<T, String> {
    let _held = FILE_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut kept = read(data);
    let made = change(&mut kept);
    write(data, &kept)?;
    Ok(made)
}

fn random_hex(bytes: usize) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut random = vec![0u8; bytes];
    getrandom::fill(&mut random).map_err(|why| why.to_string())?;
    Ok(random.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    }))
}

/// Why a phone's pairing is refused, if it is.
fn refused(phone: &Phone) -> Option<&'static str> {
    if phone.device.is_empty()
        || phone.device.len() > 200
        || !phone.device.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Some("its device token is not one");
    }
    if key_of(&phone.key).is_none() {
        return Some("its sealing key is not 32 bytes");
    }
    None
}

fn key_of(key: &str) -> Option<[u8; 32]> {
    STANDARD.decode(key).ok()?.try_into().ok()
}

/// A phone's pairing taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paired {
    /// This desktop's id, for the phone to keep.
    pub desktop: String,
    /// It was not paired just so before: a new phone, a new token, or a
    /// new name. A page pairs each time it connects, so only this is said.
    pub fresh: bool,
    /// The player forgot this phone: not paired, and nothing said.
    pub forgotten: bool,
}

/// `phone` paired for push in `data`, in place of any with its device token
/// or its key -- the same phone, its token changed, or a key made again.
///
/// # Errors
///
/// It is not a phone's pairing, too many are paired, or the file could not
/// be written.
pub fn pair(data: &Path, mut phone: Phone) -> Result<Paired, String> {
    if let Some(why) = refused(&phone) {
        return Err(format!("Push: not paired: {why}."));
    }
    phone.name = phone.name.trim().chars().take(60).collect();
    phone.added = now();
    let desktop = random_hex(16)?;
    change(data, |kept| {
        if kept.desktop.is_empty() {
            kept.desktop = desktop;
        }
        if kept.forgotten.iter().any(|gone| gone.key == phone.key) {
            return Ok(Paired {
                desktop: kept.desktop.clone(),
                fresh: false,
                forgotten: true,
            });
        }
        let same = |kept: &Phone| {
            kept.device == phone.device && kept.key == phone.key && kept.name == phone.name
        };
        if let Some(at) = kept.phones.iter().position(same) {
            phone.added = kept.phones[at].added;
            kept.phones[at] = phone;
            return Ok(Paired {
                desktop: kept.desktop.clone(),
                fresh: false,
                forgotten: false,
            });
        }
        kept.phones
            .retain(|kept| kept.device != phone.device && kept.key != phone.key);
        if kept.phones.len() >= PHONES_MOST {
            return Err(format!("Push: {PHONES_MOST} phones are paired already."));
        }
        kept.phones.push(phone);
        Ok(Paired {
            desktop: kept.desktop.clone(),
            fresh: true,
            forgotten: false,
        })
    })?
}

/// The phone the player calls `name` forgotten: no longer pushed to, and its
/// pairing turned away until [`allow`]. Its name as kept, if one was.
///
/// # Errors
///
/// The file could not be written.
pub fn forget_named(data: &Path, name: &str) -> Result<Option<String>, String> {
    change(data, |kept| {
        let at = kept
            .phones
            .iter()
            .position(|phone| phone.name.eq_ignore_ascii_case(name.trim()))?;
        let phone = kept.phones.remove(at);
        kept.forgotten.retain(|gone| gone.key != phone.key);
        kept.forgotten.push(Forgotten {
            name: phone.name.clone(),
            key: phone.key,
        });
        Some(phone.name)
    })
}

/// The phone forgotten as `name` let pair again, as its page next connects.
/// Its name as kept, if one was forgotten so.
///
/// # Errors
///
/// The file could not be written.
pub fn allow(data: &Path, name: &str) -> Result<Option<String>, String> {
    change(data, |kept| {
        let at = kept
            .forgotten
            .iter()
            .position(|gone| gone.name.eq_ignore_ascii_case(name.trim()))?;
        Some(kept.forgotten.remove(at).name)
    })
}

/// The phone with device token `device` no longer pushed to, as Apple or the
/// phone itself said: it may pair again. Whether it was paired.
///
/// # Errors
///
/// The file could not be written.
pub fn forget(data: &Path, device: &str) -> Result<bool, String> {
    change(data, |kept| {
        let before = kept.phones.len();
        kept.phones.retain(|phone| phone.device != device);
        kept.phones.len() != before
    })
}

/// `text` cut to at most `most` bytes at a character's end, an ellipsis
/// after it when cut.
fn cut(text: &str, most: usize) -> String {
    const ELLIPSIS: char = '\u{2026}';
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most.saturating_sub(ELLIPSIS.len_utf8());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{ELLIPSIS}", text[..end].trim_end())
}

/// `alert` cut to fit a push: its title to [`TITLE_MOST`] and its text to
/// [`BODY_MOST`]; whose it is, which the tap opens, kept whole.
#[must_use]
pub fn fitted(mut alert: Alert) -> Alert {
    alert.title = cut(&alert.title, TITLE_MOST);
    alert.body = cut(&alert.body, BODY_MOST);
    alert
}

/// `alert` sealed with `key`, as `CryptoKit`'s `ChaChaPoly.SealedBox` lays
/// it out, in base64.
///
/// # Errors
///
/// No randomness for the nonce.
pub fn seal(key: &[u8; 32], alert: &Alert) -> Result<String, String> {
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|why| why.to_string())?;
    let plain = serde_json::to_vec(alert).map_err(|why| why.to_string())?;
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let sealed = cipher
        .encrypt(Nonce::from_slice(&nonce), plain.as_slice())
        .map_err(|_| "not sealed".to_owned())?;
    let mut boxed = nonce.to_vec();
    boxed.extend_from_slice(&sealed);
    Ok(STANDARD.encode(boxed))
}

/// `sealed` opened with `key`, as the app opens it.
///
/// # Errors
///
/// It is not sealed with that key.
pub fn open(key: &[u8; 32], sealed: &str) -> Result<Alert, String> {
    let boxed = STANDARD.decode(sealed).map_err(|why| why.to_string())?;
    if boxed.len() < 12 + 16 {
        return Err("too short".to_owned());
    }
    let (nonce, sealed) = boxed.split_at(12);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), sealed)
        .map_err(|_| "not this key's".to_owned())?;
    serde_json::from_slice(&plain).map_err(|why| why.to_string())
}

/// What the relay said of one push.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pushed {
    Taken,
    /// The phone's token is gone: forget it.
    Gone,
    /// The relay does not know this desktop's token.
    Stranger,
    Refused(String),
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .build()
        .map_err(|why| why.to_string())
}

async fn register(client: &reqwest::Client, relay: &str) -> Result<String, String> {
    let response = client
        .post(format!("{relay}/register"))
        .send()
        .await
        .map_err(|why| format!("the relay could not be reached: {}", why.without_url()))?;
    let status = response.status();
    let body = response.bytes().await.map_err(|why| why.to_string())?;
    if !status.is_success() {
        return Err(format!(
            "the relay refused to register this desktop: {status}"
        ));
    }
    serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|said| said["desktop"].as_str().map(str::to_owned))
        .ok_or_else(|| "the relay gave no token".to_owned())
}

/// One desktop token asked of the relay at a time: pushes that find none,
/// or the same stale one, wait for the first to ask, then take what it
/// kept.
static REGISTERING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// This desktop's token from the relay: the one kept in `data`, unless it is
/// `stale` (the relay said it does not know it), when another is asked for
/// and kept.
async fn desktop_token(
    client: &reqwest::Client,
    relay: &str,
    data: &Path,
    stale: Option<&str>,
) -> Result<String, String> {
    let _one_at_a_time = REGISTERING.lock().await;
    if let Some(kept) = read(data).token
        && Some(kept.as_str()) != stale
    {
        return Ok(kept);
    }
    let made = register(client, relay).await?;
    change(data, |kept| kept.token = Some(made.clone()))?;
    Ok(made)
}

async fn send_one(
    client: &reqwest::Client,
    (relay, token): (&str, &str),
    phone: &Phone,
    sealed: String,
) -> Result<Pushed, String> {
    let note = serde_json::json!({
        "device": phone.device,
        "sandbox": phone.sandbox,
        "sealed": sealed,
    });
    let response = client
        .post(format!("{relay}/push"))
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(note.to_string())
        .send()
        .await
        .map_err(|why| format!("the relay could not be reached: {}", why.without_url()))?;
    Ok(match response.status().as_u16() {
        200..=299 => Pushed::Taken,
        410 => Pushed::Gone,
        401 => Pushed::Stranger,
        status => {
            let said = response.text().await.unwrap_or_default();
            Pushed::Refused(format!("{status} {said}"))
        }
    })
}

/// `alert` (its desktop filled in here) sent to every phone paired in
/// `data`. What went wrong, if anything, for the log.
pub async fn send(data: &Path, alert: Alert) -> Vec<String> {
    let kept = read(data);
    if kept.phones.is_empty() {
        return Vec::new();
    }
    let relay = kept.relay.clone().unwrap_or_else(|| RELAY.to_owned());
    let relay = relay.trim_end_matches('/').to_owned();
    let mut alert = fitted(alert);
    alert.desktop.clone_from(&kept.desktop);
    let client = match client() {
        Ok(client) => client,
        Err(why) => return vec![why],
    };
    let mut stale: Option<String> = None;
    let mut said = Vec::new();
    let mut gone = Vec::new();
    for phone in &kept.phones {
        let Some(key) = key_of(&phone.key) else {
            continue;
        };
        for _ in 0..2 {
            let known = match desktop_token(&client, &relay, data, stale.as_deref()).await {
                Ok(known) => known,
                Err(why) => {
                    said.push(why);
                    return said;
                }
            };
            let sealed = match seal(&key, &alert) {
                Ok(sealed) => sealed,
                Err(why) => {
                    said.push(why);
                    break;
                }
            };
            match send_one(&client, (&relay, &known), phone, sealed).await {
                Ok(Pushed::Taken) => break,
                Ok(Pushed::Gone) => {
                    gone.push(phone.device.clone());
                    said.push(format!("{} no longer takes pushes: forgotten", phone.name));
                    break;
                }
                Ok(Pushed::Stranger) => stale = Some(known),
                Ok(Pushed::Refused(why)) => {
                    said.push(format!("{}: {why}", phone.name));
                    break;
                }
                Err(why) => {
                    said.push(why);
                    break;
                }
            }
        }
    }
    for device in gone {
        let _ = forget(data, &device);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("hydra-push-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn phone(name: &str, device: &str) -> Phone {
        Phone {
            name: name.to_owned(),
            device: device.to_owned(),
            sandbox: false,
            key: STANDARD.encode([5u8; 32]),
            added: 0,
        }
    }

    fn alert() -> Alert {
        Alert {
            title: "Nisugi".to_owned(),
            body: "Someone whispers to you.".to_owned(),
            character: "Nisugi".to_owned(),
            game: "GS3".to_owned(),
            desktop: "d1".to_owned(),
        }
    }

    /// Sealed, the alert opens with its key, and with no other.
    #[test]
    fn an_alert_opens_with_its_key_alone() {
        let sealed = seal(&[5u8; 32], &alert()).expect("sealed");
        assert!(!sealed.contains("whispers"));
        assert_eq!(open(&[5u8; 32], &sealed), Ok(alert()));
        assert!(open(&[6u8; 32], &sealed).is_err());
        let boxed = STANDARD.decode(&sealed).expect("base64");
        let plain = serde_json::to_vec(&alert()).expect("json");
        assert_eq!(boxed.len(), 12 + plain.len() + 16, "nonce, text, tag");
    }

    /// A phone pairs once by its device token or its key, the same pairing
    /// again is not fresh, two phones of one name are two, and one is
    /// forgotten.
    #[test]
    fn a_phone_pairs_in_place_of_itself_and_is_forgotten() {
        let data = dir("pair");
        let first = pair(&data, phone("iPhone", "ab12")).expect("paired");
        assert_eq!(first.desktop.len(), 32);
        assert!(first.fresh);
        let again = pair(&data, phone("iPhone", "ab12")).expect("paired");
        assert_eq!(again.desktop, first.desktop);
        assert!(!again.fresh, "the same pairing, said once");
        let moved = pair(&data, phone("iPhone", "cd34")).expect("paired");
        assert!(moved.fresh);
        let kept = read(&data);
        assert_eq!(kept.phones.len(), 1, "the same phone, a new token");
        assert_eq!(kept.phones[0].device, "cd34");
        let mut other = phone("iPhone", "ee77");
        other.key = STANDARD.encode([8u8; 32]);
        pair(&data, other).expect("paired");
        assert_eq!(read(&data).phones.len(), 2, "two phones, one name");
        assert_eq!(forget(&data, "ee77"), Ok(true));
        assert!(pair(&data, phone("iPad", "not hex")).is_err());
        let mut short = phone("iPad", "ef56");
        short.key = STANDARD.encode([1u8; 8]);
        assert!(pair(&data, short).is_err());
        assert_eq!(forget(&data, "cd34"), Ok(true));
        assert!(read(&data).phones.is_empty());
        let _ = std::fs::remove_dir_all(&data);
    }

    /// Forgotten by the player, a phone's pairing is turned away as its page
    /// connects again, until it is allowed.
    #[test]
    fn a_forgotten_phone_stays_forgotten_until_allowed() {
        let data = dir("forgotten");
        pair(&data, phone("iPhone", "ab12")).expect("paired");
        assert_eq!(forget_named(&data, "iphone"), Ok(Some("iPhone".to_owned())));
        let again = pair(&data, phone("iPhone", "ab12")).expect("answered");
        assert!(again.forgotten);
        assert!(read(&data).phones.is_empty(), "turned away");
        assert_eq!(allow(&data, "IPHONE"), Ok(Some("iPhone".to_owned())));
        let allowed = pair(&data, phone("iPhone", "ab12")).expect("paired");
        assert!(allowed.fresh && !allowed.forgotten);
        assert_eq!(read(&data).phones.len(), 1);
        assert_eq!(allow(&data, "nobody"), Ok(None));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A long line is cut to fit a push: sealed, it is well inside Apple's
    /// limit, and whose it is stays whole.
    #[test]
    fn a_long_alert_is_cut_to_fit_a_push() {
        let mut long = alert();
        long.body = "\u{e9}".repeat(5000);
        long.title = "N".repeat(500);
        let fitted = fitted(long);
        assert!(fitted.body.len() <= BODY_MOST && fitted.body.ends_with('\u{2026}'));
        assert!(fitted.title.len() <= TITLE_MOST);
        assert_eq!(fitted.character, "Nisugi");
        let sealed = seal(&[5u8; 32], &fitted).expect("sealed");
        // What the relay wraps it in is a little over a hundred bytes.
        assert!(sealed.len() + 200 < 4096, "{} bytes sealed", sealed.len());
        assert_eq!(open(&[5u8; 32], &sealed).expect("opened"), fitted);
        assert_eq!(cut("short", 10), "short");
    }

    /// A relay as the tests have it, on a port of its own: how many times a
    /// desktop registered, and every push taken.
    async fn relay() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use std::sync::atomic::Ordering;
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bound");
        let at = listener.local_addr().expect("an address");
        let registered = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = std::sync::Arc::clone(&registered);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let counted = std::sync::Arc::clone(&counted);
                tokio::spawn(async move {
                    let mut asked = Vec::new();
                    let mut buf = [0u8; 4096];
                    while let Ok(n @ 1..) = stream.read(&mut buf).await {
                        asked.extend_from_slice(&buf[..n]);
                        let text = String::from_utf8_lossy(&asked);
                        let Some(head) = text.find("\r\n\r\n") else {
                            continue;
                        };
                        let length = text[..head]
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|n| n.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if asked.len() >= head + 4 + length {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&asked);
                    let answer = if text.starts_with("POST /register") {
                        // Slow, as a relay far away is: the others wait meanwhile.
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        let n = counted.fetch_add(1, Ordering::SeqCst);
                        let body = format!("{{\"desktop\":\"token{n}\"}}");
                        format!(
                            "HTTP/1.1 201 Created\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                            body.len()
                        )
                    } else {
                        "HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                            .to_owned()
                    };
                    let _ = stream.write_all(answer.as_bytes()).await;
                });
            }
        });
        (format!("http://{at}"), registered)
    }

    /// Five pushes at once with no desktop token yet register once: the
    /// others wait and take the token the first kept.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn pushes_at_once_register_the_desktop_once() {
        let data = dir("once");
        let (url, registered) = relay().await;
        pair(&data, phone("iPhone", "ab12")).expect("paired");
        change(&data, |kept| kept.relay = Some(url)).expect("pointed at the relay");
        let mut sends = tokio::task::JoinSet::new();
        for _ in 0..5 {
            let data = data.clone();
            sends.spawn(async move { send(&data, alert()).await });
        }
        while let Some(said) = sends.join_next().await {
            assert_eq!(said.expect("ran"), Vec::<String>::new());
        }
        assert_eq!(registered.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(read(&data).token.as_deref(), Some("token0"));
        let _ = std::fs::remove_dir_all(&data);
    }

    /// No phone paired, nothing is sent and nothing is said.
    #[tokio::test]
    async fn with_no_phone_nothing_is_sent() {
        let data = dir("none");
        assert!(send(&data, alert()).await.is_empty());
    }
}
