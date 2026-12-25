use super::{Rest, Session};
use crate::cover_service::Cover;
use crate::session::artwork::TitleArtwork;
use crate::session::cover_address::{self, unknown, CoverRequest};
use crate::session::intent::{CoverEdit, SessionOutcome};
use crate::{AppError, Result};

impl Session {
    pub(super) fn begin_cover_edit(&self, binding: u64, edit: CoverEdit) -> Rest {
        self.transition(|state| {
            if state.binding != binding {
                return Rest::Done(SessionOutcome::EditLost);
            }
            let source = match edit {
                CoverEdit::Clear => {
                    state.clear_cover();
                    return Rest::Done(SessionOutcome::Applied);
                }
                CoverEdit::Drop(paths) => match crate::cover_source::dropped_cover_path(paths) {
                    Some(path) => CoverSource::File(path),
                    None => return Rest::Done(SessionOutcome::Applied),
                },
                CoverEdit::File(path) => CoverSource::File(path),
                CoverEdit::Url(url) => CoverSource::Url(url),
                CoverEdit::Paste(text) => CoverSource::pasted(text),
            };
            if let CoverSource::Url(url) = &source {
                if url.trim().is_empty() {
                    state.cover_url_required();
                    return Rest::Done(SessionOutcome::CoverLoadFailed);
                }
                if !is_web_address(url.trim()) {
                    state.cover_url_not_web_address();
                    return Rest::Done(SessionOutcome::CoverLoadFailed);
                }
            }
            let request = state.begin_cover_request(matches!(source, CoverSource::Url(_)));
            Rest::CoverLoad {
                source,
                started: (binding, request),
            }
        })
    }

    pub(super) async fn load_cover(
        &self,
        source: CoverSource,
        started: (u64, u64),
    ) -> SessionOutcome {
        let from_url = matches!(source, CoverSource::Url(_));
        if from_url {
            self.publish();
        }
        let result = match source {
            CoverSource::File(path) => crate::cover_source::load_cover_art_file(path).await,
            CoverSource::Url(url) => self
                .inner
                .deps
                .tasks
                .until_closing(self.inner.network.covers.remote_full(url.trim()))
                .await
                .map(|cover| cover.to_vec()),
        };
        self.transition(|state| {
            if state.binding != started.0 {
                return SessionOutcome::EditLost;
            }
            if state.cover_request() != started.1 {
                return SessionOutcome::Superseded;
            }
            if state.cover_load_finished(from_url, result) {
                SessionOutcome::Applied
            } else {
                SessionOutcome::CoverLoadFailed
            }
        })
    }

    pub(crate) async fn cover(&self, address: &str) -> Result<Option<Cover>> {
        let request = CoverRequest::parse(address).inspect_err(|_| {
            log::warn!("cover_load outcome=refused reason=malformed_address");
        })?;
        self.serve_cover(&request).await.inspect_err(|error| {
            log::info!(
                "cover_load kind={} outcome=failed reason={error}",
                request.describe()
            );
        })
    }

    async fn serve_cover(&self, request: &CoverRequest) -> Result<Option<Cover>> {
        let covers = &self.inner.network.covers;
        match request {
            CoverRequest::Remote { url } => {
                if !self.offers_remote_cover(url) {
                    return Err(unknown());
                }
                Ok(Some(covers.remote_small(url).await?))
            }
            CoverRequest::Audio { path } => {
                let path = abb_media_pipeline::audio::validate_input_audio_path(path)?;
                if !self.lock().lists_source(&path) {
                    return Err(unknown());
                }
                covers.embedded_small(&path).await
            }
            CoverRequest::Session { revision } => {
                Ok(self.lock().displayed_cover_at(*revision).map(Cover::from))
            }
            CoverRequest::Preview { run_id } => {
                let artwork = {
                    let state = self.lock();
                    let current = state.preview.matches(run_id);
                    current.then(|| state.preview.artwork.clone())
                };
                self.title_cover(artwork.ok_or_else(unknown)?).await
            }
            CoverRequest::Export { id, index } => {
                let artwork = self.lock().export_artwork.title(id, *index);
                self.title_cover(artwork.ok_or_else(unknown)?).await
            }
        }
    }

    fn offers_remote_cover(&self, url: &str) -> bool {
        let address = cover_address::remote(url);
        self.lock().lookup_offers_cover(url)
            || self.inner.deps.remote.library_offers_cover(&address)
    }

    async fn title_cover(&self, artwork: TitleArtwork) -> Result<Option<Cover>> {
        match artwork {
            TitleArtwork::None => Ok(None),
            TitleArtwork::Source(path) => self.inner.network.covers.embedded_small(&path).await,
            TitleArtwork::Bytes(bytes) => {
                #[expect(clippy::disallowed_methods, reason = "joined by title_cover")]
                let rendered = tokio::task::spawn_blocking(move || {
                    abb_media_pipeline::metadata::render_display_thumbnail(&bytes)
                })
                .await
                .map_err(|error| AppError::General(format!("Cover task failed: {error}")))?;
                Ok(Some(Cover::from(rendered?)))
            }
        }
    }
}

fn is_web_address(text: &str) -> bool {
    reqwest::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

pub(super) enum CoverSource {
    File(String),
    Url(String),
}

impl CoverSource {
    pub(super) fn pasted(text: String) -> Self {
        let text = text.trim();
        if std::path::Path::new(text).is_absolute() {
            Self::File(text.into())
        } else {
            Self::Url(text.into())
        }
    }
}
