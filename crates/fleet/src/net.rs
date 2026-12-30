//! SSRF guard for any endpoint supplied by a peer or agent (webhook fallback, manual peer).

use std::net::IpAddr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointError {
    NotHttps,
    PrivateAddress,
    BadPort,
    BadHost,
}

/// Accept only explicit HTTPS on 443 to a public hostname. Literal IPs, loopback, link-local,
/// RFC1918 and `.local`/`.internal` names are refused: px1 itself has no outbound HTTP client, so
/// this is defence in depth for the tunnel webhook fallback.
pub fn validate_endpoint(url: &str) -> Result<(), EndpointError> {
    let rest = url.strip_prefix("https://").ok_or(EndpointError::NotHttps)?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = if let Some(end) = authority.find(']') {
        let rest = &authority[end + 1..];
        let port = if let Some(p) = rest.strip_prefix(':') { p.parse::<u16>().map_err(|_| EndpointError::BadPort)? } else { 443 };
        (&authority[..=end], port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().map_err(|_| EndpointError::BadPort)?),
            None => (authority, 443),
        }
    };
    if host.is_empty() || host.len() > 253 || host.contains('@') || host.contains(' ') {
        return Err(EndpointError::BadHost);
    }
    if port != 443 { return Err(EndpointError::BadPort); }
    if host.ends_with(".local") || host.ends_with(".internal") || host.ends_with(".localhost") {
        return Err(EndpointError::PrivateAddress);
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_public(ip) { return Ok(()); }
        return Err(EndpointError::PrivateAddress);
    }
    // Literal IPv6 in brackets: strip them before the check above handled plain addresses.
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        return if is_public(ip) { Ok(()) } else { Err(EndpointError::PrivateAddress) };
    }
    if !host.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
        return Err(EndpointError::BadHost);
    }
    Ok(())
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified()
            || v.is_multicast() || v.is_broadcast() || (v.octets()[0] == 100 && v.octets()[1] & 0xc0 == 0x40)),
        IpAddr::V6(v) => !(v.is_loopback() || v.is_unspecified() || v.is_multicast()
            || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80
            || v.to_ipv4_mapped().is_some_and(is_public_v4)),
    }
}

fn is_public_v4(v: std::net::Ipv4Addr) -> bool {
    !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_https_endpoints_are_allowed() {
        assert_eq!(validate_endpoint("https://ntfy.sh/topic"), Ok(()));
        assert_eq!(validate_endpoint("http://ntfy.sh/topic"), Err(EndpointError::NotHttps));
        assert_eq!(validate_endpoint("https://127.0.0.1/px1/self"), Err(EndpointError::PrivateAddress));
        assert_eq!(validate_endpoint("https://169.254.169.254/latest/meta-data"), Err(EndpointError::PrivateAddress));
        assert_eq!(validate_endpoint("https://[::1]/"), Err(EndpointError::PrivateAddress));
        assert_eq!(validate_endpoint("https://10.0.0.5:8443/"), Err(EndpointError::BadPort));
        assert_eq!(validate_endpoint("https://printer.local/"), Err(EndpointError::PrivateAddress));
        assert_eq!(validate_endpoint("https://evil@ntfy.sh/"), Err(EndpointError::BadHost));
    }
}
