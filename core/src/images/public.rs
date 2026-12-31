//! Images come from the internet alone. A message could otherwise have the Mac send a request to a
//! router, a printer or a server only this network reaches, and be told by what loads what's
//! there. Every name is looked up here, each redirect's too, and only the addresses anyone could
//! reach are connected to: looked at after the lookup, so a public name that leads to a private
//! address is no way in.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use ureq::config::Config;
use ureq::http::Uri;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

/// Looks names up as ureq does, and keeps only the public addresses.
#[derive(Debug, Default)]
pub(super) struct Public(DefaultResolver);

impl Resolver for Public {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        let mut public = self.empty();
        for address in found.iter().filter(|address| is_public(address.ip())) {
            public.push(*address);
        }
        match public.is_empty() {
            true => Err(ureq::Error::Other(Box::new(Local))),
            false => Ok(public),
        }
    }
}

/// What was asked for has no address but the local network's.
#[derive(Debug)]
pub(super) struct Local;

impl fmt::Display for Local {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "it's on the local network")
    }
}

impl std::error::Error for Local {}

/// Whether `address` is one anyone on the internet could reach: not this Mac's own, a private
/// network's, one that's only good on the cable it's on, nor one for many at once. 198.18.0.0/15
/// passes: it's set aside for measuring networks, and some VPNs answer every lookup with it.
fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_v4(address),
        IpAddr::V6(address) => is_public_v6(address),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    // A provider's own network behind one address (100.64.0.0/10), and VPNs between one's own.
    let shared = first == 100 && (64..128).contains(&second);
    // 0.0.0.0/8 reaches this Mac, and 192.0.0.0/24 is for protocols on the network itself.
    let own = first == 0 || (first, second, third) == (192, 0, 0);
    !(shared
        || own
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_multicast()
        // 240.0.0.0/4 is nobody's, and its last one everybody's here.
        || first >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    let last_v4 = || {
        let [.., high, low] = segments;
        let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
        Ipv4Addr::new(a, b, c, d)
    };
    match segments {
        // An IPv4 address written as IPv6 is what it is: mapped (`::ffff:`), the old way (`::`,
        // this Mac's `::1` and `::` among them), or as a network without IPv4 reaches one.
        [0, 0, 0, 0, 0, 0xffff | 0, _, _] | [0x64, 0xff9b, 0, 0, 0, 0, _, _] => {
            is_public_v4(last_v4())
        }
        // The same for a network's own use.
        [0x64, 0xff9b, 1, ..] => false,
        // 6to4: the IPv4 address it goes through.
        [0x2002, high, low, ..] => {
            let ([a, b], [c, d]) = (high.to_be_bytes(), low.to_be_bytes());
            is_public_v4(Ipv4Addr::new(a, b, c, d))
        }
        // fc00::/7 private, fe80::/10 this cable's, fec0::/10 private once, ff00::/8 many.
        [first, ..] => {
            first & 0xfe00 != 0xfc00 && first & 0xff80 != 0xfe80 && first & 0xff00 != 0xff00
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::{SocketAddr, TcpListener};

    use super::super::{agent, agent_with, is_local};
    use super::*;

    #[test]
    fn only_addresses_anyone_could_reach_are_public() {
        for address in [
            "127.0.0.1",
            "127.8.8.8",
            "0.0.0.0",
            "10.1.2.3",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.100.100",
            "192.0.0.1",
            "224.0.0.251",
            "255.255.255.255",
            "::1",
            "::",
            "::ffff:192.168.1.1",
            "::ffff:127.0.0.1",
            "64:ff9b::10.0.0.1",
            "64:ff9b:1::1",
            "2002:c0a8:101::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "fec0::1",
            "ff02::fb",
        ] {
            assert!(!is_public(address.parse().unwrap()), "{address}");
        }
        for address in [
            "93.184.215.14",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.0.1",
            "100.128.0.1",
            "192.0.1.1",
            "198.18.0.7",
            "2606:4700::6810:84e5",
            "::ffff:93.184.215.14",
            "64:ff9b::93.184.215.14",
            "2002:5db8:d70e::1",
        ] {
            assert!(is_public(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn nothing_on_this_mac_is_asked_for_an_image() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        server.set_nonblocking(true).unwrap();
        let port = server.local_addr().unwrap().port();
        for host in ["127.0.0.1", "localhost", "[::ffff:127.0.0.1]", "2130706433"] {
            let url = format!("http://{host}:{port}/pixel.png");
            let error = anyhow::Error::from(agent(false).get(&url).call().unwrap_err());
            assert!(is_local(&error), "{host}: {error:#}");
        }
        let nobody = server.accept().unwrap_err();
        assert_eq!(nobody.kind(), std::io::ErrorKind::WouldBlock);
    }

    /// Has `web.example` at an address here, and looks the rest up as images do.
    #[derive(Debug)]
    struct Web(SocketAddr, Public);

    impl Resolver for Web {
        fn resolve(
            &self,
            uri: &Uri,
            config: &Config,
            timeout: NextTimeout,
        ) -> Result<ResolvedSocketAddrs, ureq::Error> {
            if uri.host() != Some("web.example") {
                return self.1.resolve(uri, config, timeout);
            }
            let mut found = self.empty();
            found.push(self.0);
            Ok(found)
        }
    }

    #[test]
    fn a_redirect_to_the_local_network_isnt_followed() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap();
        let answering = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 1024];
            let _ = stream.read(&mut request).unwrap();
            let answer = "HTTP/1.1 302 Found\r\nLocation: http://192.168.1.1/restart\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n";
            stream.write_all(answer.as_bytes()).unwrap();
        });
        let agent = agent_with(false, Web(address, Public::default()));
        let error = agent.get("http://web.example/logo.png").call().unwrap_err();
        assert!(is_local(&anyhow::Error::from(error)));
        answering.join().unwrap();
    }
}
