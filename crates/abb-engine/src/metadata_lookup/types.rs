#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataSource {
    Audnexus,
    Openlibrary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataLookupDiagnosticKind {
    AsinDirectLookupUnavailableTextSearchUsed,
    SourceFailedPartialResults,
    AudnexusDetailUnavailableAudibleOnlyResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataLookupDiagnostic {
    pub kind: MetadataLookupDiagnosticKind,
    pub source: Option<MetadataSource>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataLookupResponse {
    pub results: Vec<OnlineMetadataResult>,
    pub diagnostics: Vec<MetadataLookupDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnlineMetadataResult {
    pub source: MetadataSource,
    pub source_id: String,
    pub title: String,
    pub authors: Vec<String>,
    pub narrators: Vec<String>,
    pub series: Option<String>,
    pub series_part: Option<String>,
    pub subseries: Option<String>,
    pub subseries_part: Option<String>,
    pub description: Option<String>,
    pub published_date: Option<String>,
    pub duration_seconds: Option<u32>,
    pub cover_url: Option<String>,
    pub cover: Option<String>,
    pub audible_only: Option<bool>,
}
