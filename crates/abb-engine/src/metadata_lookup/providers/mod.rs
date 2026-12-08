pub(super) mod audible;
pub(super) mod audnexus;
pub(super) mod openlibrary;

const AUDNEXUS_BASE_URL: &str = "https://api.audnex.us";
const OPENLIBRARY_BASE_URL: &str = "https://openlibrary.org";

#[derive(Clone, Debug)]
pub(in crate::metadata_lookup) struct ProviderEndpoints {
    audnexus: String,
    audible: String,
    openlibrary: String,
}

impl ProviderEndpoints {
    pub(in crate::metadata_lookup) fn production() -> Self {
        Self::at(
            AUDNEXUS_BASE_URL,
            format!("{}{{tld}}", abb_audible_core::AUDIBLE_API_HOST_PREFIX),
            OPENLIBRARY_BASE_URL,
        )
    }

    pub(in crate::metadata_lookup) fn at(
        audnexus: impl Into<String>,
        audible: impl Into<String>,
        openlibrary: impl Into<String>,
    ) -> Self {
        Self {
            audnexus: audnexus.into(),
            audible: audible.into(),
            openlibrary: openlibrary.into(),
        }
    }

    fn audible_for(&self, tld: &str) -> String {
        self.audible.replace("{tld}", tld)
    }
}
