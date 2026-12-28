use super::*;

#[test]
fn cover_url_policy_accepts_only_https_domains_and_public_literals() {
    let cases = [
        ("https://example.com/cover.jpg", true),
        ("https://8.8.8.8/cover.jpg", true),
        ("https://[2001:4860:4860::8888]/cover.jpg", true),
        ("http://example.com/cover.jpg", false),
        ("https://", false),
        ("https://169.254.169.254/latest/meta-data", false),
        ("https://[::1]/cover.jpg", false),
        ("https://[::ffff:127.0.0.1]/cover.jpg", false),
    ];
    for (url, allowed) in cases {
        assert_eq!(
            Url::parse(url).is_ok_and(|url| check_cover_url(&url).is_ok()),
            allowed,
            "{url}"
        );
    }
}

#[test]
fn public_unicast_policy_rejects_iana_special_ipv4_and_ipv6_ranges() {
    let cases = [
        ("1.1.1.1", true),
        ("8.8.8.8", true),
        ("100.63.255.255", true),
        ("100.128.0.0", true),
        ("198.17.255.255", true),
        ("198.20.0.0", true),
        ("223.255.255.255", true),
        ("0.0.0.0", false),
        ("0.1.2.3", false),
        ("10.0.0.1", false),
        ("100.64.0.0", false),
        ("100.127.255.255", false),
        ("127.0.0.1", false),
        ("169.254.169.254", false),
        ("172.16.0.1", false),
        ("192.0.0.1", false),
        ("192.0.2.1", false),
        ("192.88.99.1", false),
        ("192.168.1.1", false),
        ("198.18.0.1", false),
        ("198.19.255.254", false),
        ("198.51.100.1", false),
        ("203.0.113.1", false),
        ("224.0.0.1", false),
        ("240.0.0.1", false),
        ("255.255.255.255", false),
        ("2001:200::1", true),
        ("2001:4860:4860::8888", true),
        ("2606:4700:4700::1111", true),
        ("3fff:1000::1", true),
        ("::", false),
        ("::1", false),
        ("::ffff:8.8.8.8", false),
        ("::ffff:127.0.0.1", false),
        ("64:ff9b::8.8.8.8", false),
        ("100::1", false),
        ("1fff:ffff::1", false),
        ("2001::1", false),
        ("2001:1ff:ffff::1", false),
        ("2001:2::1", false),
        ("2001:db8::1", false),
        ("2002:7f00:1::1", false),
        ("3fff::1", false),
        ("3fff:fff:ffff::1", false),
        ("4000::1", false),
        ("fc00::1", false),
        ("fd00::1", false),
        ("fe80::1", false),
        ("ff02::1", false),
    ];
    for (addr, allowed) in cases {
        let ip: IpAddr = addr.parse().expect("ip");
        assert_eq!(is_public_unicast(ip), allowed, "{addr}");
    }
}

#[tokio::test]
async fn resolver_rejects_localhost() {
    let resolver = PublicIpResolver;
    let name: Name = "localhost".parse().expect("valid DNS name");
    let result = resolver.resolve(name).await;
    assert!(result.is_err());
}
