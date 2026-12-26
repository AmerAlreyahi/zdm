//! For an engine on a server: a site must not send it to places only the server can reach, such as itself, the services
//! beside it, or the network at home. What it gets there would end up in a folder that others see.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use if_addrs::IfAddr;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::{Host, Url};

#[doc(hidden)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Guard {
    /// On the computer of a person, who may go where they like.
    #[default]
    Off,
    On,
    /// For tests, which have only their own computer: that counts as the network at home.
    Test,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Place {
    Public,
    /// At home. Only where a person has written it, not where a site leads.
    Near,
    /// The server itself, and what is only for machines.
    Never,
}

#[derive(Debug)]
pub(crate) struct Inside;

impl std::fmt::Display for Inside {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an address inside of the network")
    }
}

impl std::error::Error for Inside {}

fn place_v4(ip: Ipv4Addr) -> Place {
    let [a, b, ..] = ip.octets();
    if ip.is_private() || (a == 100 && (64..128).contains(&b)) {
        return Place::Near;
    }
    let machines = a == 0
        || a >= 224
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_documentation()
        || matches!((a, b), (192, 0) | (198, 18 | 19));
    if machines { Place::Never } else { Place::Public }
}

/// The address of the old kind that some new ones carry in them, and lead to.
fn inner(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let (a, b) = match ip.segments() {
        [0x64, 0xff9b, 0, 0, 0, 0, a, b] => (a, b),
        [0, 0, 0, 0, 0, 0xffff, a, b] | [0, 0, 0, 0, 0xffff, 0, a, b] => (a, b),
        // `::` and `::1` are something else.
        [0, 0, 0, 0, 0, 0, a, b] if a != 0 || b > 1 => (a, b),
        [0x2002, a, b, ..] => (a, b),
        _ => return None,
    };
    Some(Ipv4Addr::from((u32::from(a) << 16) | u32::from(b)))
}

fn place_v6(ip: Ipv6Addr) -> Place {
    let s = ip.segments();
    if let Some(old) = inner(ip) {
        return place_v4(old);
    }
    match s {
        // Only what is given out on the internet.
        [first, ..] if first & 0xe000 == 0x2000 => {
            if s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8) {
                Place::Never
            } else {
                Place::Public
            }
        }
        [first, ..] if first & 0xfe00 == 0xfc00 => Place::Near,
        _ => Place::Never,
    }
}

fn prefix(addr: &IfAddr) -> u8 {
    match addr {
        IfAddr::V4(a) => a.prefixlen,
        // One alone (/128) is usual where a router gives them out. Those beside it are in the same /64 all the same.
        IfAddr::V6(a) => a.prefixlen.min(64),
    }
}

/// What an address is for a computer that has `own` itself. With IPv6 a computer at home often has a public one, and so do
/// those beside it.
fn beside(ip: IpAddr, own: IpAddr, prefix: u8) -> Place {
    let bits = |ip: IpAddr| match ip {
        IpAddr::V4(ip) => (u128::from(u32::from(ip)) << 96, 32),
        IpAddr::V6(ip) => (u128::from(ip), 128),
    };
    let ((a, size), (b, other)) = (bits(ip), bits(own));
    if size != other {
        Place::Public
    } else if a == b {
        Place::Never
    } else if prefix > 0 && (a ^ b).leading_zeros() >= u32::from(prefix) {
        Place::Near
    } else {
        Place::Public
    }
}

impl Guard {
    pub(crate) fn place(self, ip: IpAddr) -> Place {
        if self == Self::Test && ip.is_loopback() {
            return Place::Near;
        }
        let ip = ip.to_canonical();
        let place = match ip {
            IpAddr::V4(ip) => place_v4(ip),
            IpAddr::V6(ip) => place_v6(ip),
        };
        // Asked each time: a server may move to another network. Without an answer nothing is taken for public.
        match if_addrs::get_if_addrs() {
            Ok(own) => {
                let carried = if let IpAddr::V6(ip) = ip { inner(ip).map(IpAddr::V4) } else { None };
                let near = |ip: IpAddr| own.iter().map(move |one| beside(ip, one.ip(), prefix(&one.addr)));
                std::iter::once(ip).chain(carried).flat_map(near).fold(place, Place::max)
            }
            Err(_) => place.max(Place::Near),
        }
    }
}

/// Finds the address of a name, and gives only those that may be reached. The connection goes to these very ones.
pub(crate) struct Finder {
    pub guard: Guard,
    pub most: Place,
}

impl Resolve for Finder {
    fn resolve(&self, name: Name) -> Resolving {
        let (guard, most) = (self.guard, self.most);
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let any = !all.is_empty();
            let good: Vec<_> = all.into_iter().filter(|a| guard.place(a.ip()) <= most).collect();
            if any && good.is_empty() {
                return Err(Inside.into());
            }
            Ok(Box::new(good.into_iter()) as Addrs)
        })
    }
}

/// A name that is only known at home, or an address. Nobody outside can make such a name lead somewhere else.
fn is_of_home(link: &Url) -> bool {
    match link.host() {
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.')
                || [".local", ".lan", ".home", ".home.arpa", ".internal"].iter().any(|e| name.ends_with(e))
        }
        Some(_) => true,
        None => false,
    }
}

/// Whether somebody has written a link into the network at home, or one nobody can read. All others lead only to the public
/// internet, whatever their name turns out to be.
pub fn leads_home(link: &str) -> bool {
    let Ok(link) = Url::parse(link.trim()) else { return true };
    match link.host() {
        Some(Host::Ipv4(ip)) => Guard::On.place(ip.into()) != Place::Public,
        Some(Host::Ipv6(ip)) => Guard::On.place(ip.into()) != Place::Public,
        _ => is_of_home(&link) || link.host().is_none(),
    }
}

/// How the engine asks sites.
pub(crate) struct Http {
    /// Goes where it may always go.
    usual: reqwest::Client,
    /// Goes to the network at home too. None where everything is allowed.
    home: Option<(Guard, reqwest::Client)>,
}

impl Http {
    pub fn new(guard: Guard, make: impl Fn() -> reqwest::ClientBuilder) -> reqwest::Result<Self> {
        if guard == Guard::Off {
            return Ok(Self { usual: make().build()?, home: None });
        }
        // Whoever stands in between would look for the name, and not we.
        let with = |most| make().no_proxy().dns_resolver(Arc::new(Finder { guard, most })).build();
        Ok(Self { usual: with(Place::Public)?, home: Some((guard, with(Place::Near)?)) })
    }

    /// Who may ask for `url`, which `link` has led to.
    pub fn for_step(&self, url: &Url, link: &Url) -> Result<&reqwest::Client, Inside> {
        let Some((guard, home)) = &self.home else { return Ok(&self.usual) };
        let written = url.host() == link.host() && is_of_home(link);
        let most = if written { Place::Near } else { Place::Public };
        let ip = match url.host() {
            Some(Host::Ipv4(ip)) => Some(IpAddr::from(ip)),
            Some(Host::Ipv6(ip)) => Some(IpAddr::from(ip)),
            _ => None,
        };
        // No name has to be found for these, so nobody else looks at them.
        if ip.is_some_and(|ip| guard.place(ip) > most) {
            return Err(Inside);
        }
        Ok(if written { home } else { &self.usual })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn z38_where_a_server_may_go() {
        let place = |ip: &str| Guard::On.place(ip.parse().unwrap());
        for ip in ["1.1.1.1", "93.184.215.14", "2606:4700::1111", "::ffff:1.1.1.1", "64:ff9b::101:101"] {
            assert_eq!(place(ip), Place::Public, "{ip}");
        }
        for ip in [
            "10.0.0.1",
            "172.16.5.5",
            "192.168.1.1",
            "100.100.1.1",
            "fd00::1",
            "::ffff:192.168.1.1",
            "2002:c0a8:101::1",
        ] {
            assert_eq!(place(ip), Place::Near, "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "127.9.9.9",
            "0.0.0.0",
            "169.254.169.254",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.0.1",
            "198.18.0.1",
            "::1",
            "::",
            "fe80::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
            "2001:db8::1",
            "2001::1",
            "fec0::1",
        ] {
            assert_eq!(place(ip), Place::Never, "{ip}");
        }
    }

    #[test]
    fn z38_the_computers_beside_a_server_are_at_home() {
        let place = |ip: &str, own: &str, prefix| beside(ip.parse().unwrap(), own.parse().unwrap(), prefix);
        assert_eq!(place("2a01:4f8:1:2::5", "2a01:4f8:1:2::5", 64), Place::Never);
        assert_eq!(place("2a01:4f8:1:2::9", "2a01:4f8:1:2::5", 64), Place::Near);
        assert_eq!(place("2a01:4f8:1:3::9", "2a01:4f8:1:2::5", 64), Place::Public);
        assert_eq!(place("203.0.114.9", "203.0.114.5", 24), Place::Near);
        assert_eq!(place("203.0.115.9", "203.0.114.5", 24), Place::Public);
        assert_eq!(
            place("203.0.115.9", "203.0.114.5", 0),
            Place::Public,
            "a way to everywhere is no network"
        );
        assert_eq!(place("203.0.114.9", "2a01::1", 1), Place::Public);
        let one = if_addrs::Ifv6Addr {
            ip: "2a01:4f8:1:2::5".parse().unwrap(),
            netmask: Ipv6Addr::from(u128::MAX),
            prefixlen: 128,
            broadcast: None,
        };
        assert_eq!(place("2a01:4f8:1:2::9", "2a01:4f8:1:2::5", prefix(&IfAddr::V6(one))), Place::Near);
        // The addresses this very computer has now, also inside of new ones.
        for own in if_addrs::get_if_addrs().unwrap() {
            assert_eq!(Guard::On.place(own.ip()), Place::Never, "{own:?}");
            if let IpAddr::V4(ip) = own.ip() {
                let [a, b, c, d] = ip.octets();
                for new in [
                    format!("64:ff9b::{a:x}{b:02x}:{c:x}{d:02x}"),
                    format!("2002:{a:x}{b:02x}:{c:x}{d:02x}::1"),
                ] {
                    assert_eq!(Guard::On.place(new.parse().unwrap()), Place::Never, "{new}");
                }
            }
        }
    }

    #[test]
    fn z39_links_into_the_network_at_home() {
        for home in [
            "http://192.168.1.5/x",
            "http://nas/x",
            "http://nas.local./x",
            "http://[fd00::1]/",
            "http://127.0.0.1/",
            "http://3232235777/",
            "x",
        ] {
            assert!(leads_home(home), "{home}");
        }
        for away in ["https://example.org/x", "http://1.1.1.1/x", " https://nas.example.org/ "] {
            assert!(!leads_home(away), "{away}");
        }
    }

    #[test]
    fn z38_a_site_can_not_send_a_server_home() {
        let http = Http::new(Guard::On, reqwest::Client::builder).unwrap();
        let may =
            |url: &str, link: &str| http.for_step(&url.parse().unwrap(), &link.parse().unwrap()).is_ok();
        assert!(may("https://example.org/a", "https://example.org/a"));
        assert!(may("http://192.168.1.5/film", "http://192.168.1.5/film"), "written by a person");
        assert!(
            !may("http://192.168.1.1/", "https://example.org/a")
                && !may("http://192.168.1.1/", "http://192.168.1.5/")
        );
        for own in [
            "http://127.0.0.1/",
            "http://[::1]/",
            "http://169.254.169.254/latest",
            "http://2130706433/",
            "http://0x7f.1/",
        ] {
            assert!(!may(own, own) && !may(own, "https://example.org/a"), "{own}");
        }
    }
}
