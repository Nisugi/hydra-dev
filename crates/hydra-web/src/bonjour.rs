//! The page announced on the home network (Bonjour: DNS-SD over mDNS), so
//! the HydraFE app lists this computer without its address typed in: a service
//! of type `_hydra._tcp` on the page's port, named for this computer, for
//! as long as the page is served there. The announcement says only where
//! the page is; a phone still pairs once, by the hub's code.
//!
//! Its record says `v=1`, what the app may expect of the page: the pairing
//! in the address (`#pairing=`), `app=1`, and `hydra://hydras` for the way
//! back to the app's list.

use std::net::IpAddr;

use mdns_sd::{ServiceDaemon, ServiceInfo};

/// The service type the app looks for.
const SERVICE: &str = "_hydra._tcp.local.";

/// The page announced while this is held; let go of, it is withdrawn.
pub(crate) struct Announced {
    daemon: ServiceDaemon,
    fullname: String,
}

impl Announced {
    /// Announce the page served on `port` at `ip`, or at every address of
    /// this computer when its address on the home network is not known.
    ///
    /// # Errors
    ///
    /// Why it could not be announced: the page is still served, and found
    /// by its address or its code.
    pub(crate) fn start(port: u16, ip: Option<IpAddr>) -> Result<Self, String> {
        let computer = computer_name();
        let name = format!("Hydra on {computer}");
        // A host name of Hydra's own, so the system's answers for the
        // computer's own name are never contradicted.
        let host = format!("hydra-{}.local.", label(&computer));
        let properties = [("v", "1"), ("computer", computer.as_str())];
        let info = match ip {
            Some(ip) => ServiceInfo::new(SERVICE, &name, &host, ip, port, &properties[..]),
            None => ServiceInfo::new(SERVICE, &name, &host, "", port, &properties[..])
                .map(ServiceInfo::enable_addr_auto),
        }
        .map_err(|why| why.to_string())?;
        let fullname = info.get_fullname().to_owned();
        let daemon = ServiceDaemon::new().map_err(|why| why.to_string())?;
        daemon.register(info).map_err(|why| why.to_string())?;
        Ok(Self { daemon, fullname })
    }
}

impl Drop for Announced {
    fn drop(&mut self) {
        // Withdrawn, so the app's list drops this computer at once rather than
        // when the record's time runs out.
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

/// This computer's name, as its owner knows it.
fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "this computer".to_owned())
}

/// `name` as one label of a host name: lower case letters, digits and
/// hyphens, at most 50 of them.
fn label(name: &str) -> String {
    let label: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(50)
        .collect();
    let label = label.trim_matches('-');
    if label.is_empty() {
        "pc".to_owned()
    } else {
        label.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use mdns_sd::ServiceEvent;

    use super::*;

    /// A computer's name becomes a label a host name may carry.
    #[test]
    fn a_computer_name_is_made_a_host_label() {
        assert_eq!(label("DESKTOP-AB12C"), "desktop-ab12c");
        assert_eq!(label("Shawn's PC"), "shawn-s-pc");
        assert_eq!(label("--"), "pc");
    }

    /// The page announced is heard by a browser on the same computer, on
    /// its port, its record saying what the app may expect.
    #[test]
    #[ignore = "uses this computer's network"]
    fn the_page_announced_is_heard_on_this_computer() {
        let port = 48_123;
        let _announced = Announced::start(port, None).unwrap();
        let browser = ServiceDaemon::new().unwrap();
        let heard = browser.browse(SERVICE).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while let Ok(event) = heard.recv_deadline(deadline) {
            if let ServiceEvent::ServiceResolved(found) = event
                && found.get_port() == port
            {
                assert_eq!(found.get_property_val_str("v"), Some("1"));
                let _ = browser.shutdown();
                return;
            }
        }
        panic!("the page was not heard within ten seconds");
    }
}
