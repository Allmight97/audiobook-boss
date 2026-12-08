pub const AUDIBLE_API_HOST_PREFIX: &str = "https://api.audible.";
pub const AUDIBLE_WEBSITE_HOST_PREFIX: &str = "https://www.audible.";

pub fn audible_api_base_url(domain: &str) -> String {
    format!("{AUDIBLE_API_HOST_PREFIX}{domain}")
}

pub fn audible_website_base_url(domain: &str) -> String {
    format!("{AUDIBLE_WEBSITE_HOST_PREFIX}{domain}")
}

pub fn audible_website_domain(domain: &str) -> String {
    format!("audible.{domain}")
}

pub fn audible_region_domain(region: &str) -> &'static str {
    match region {
        "au" => "com.au",
        "ca" => "ca",
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "in" => "in",
        "it" => "it",
        "jp" => "co.jp",
        "uk" => "co.uk",
        "us" => "com",
        _ => "com",
    }
}
