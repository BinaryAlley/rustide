//! Downloading a public image over HTTPS with the operating system's certificate store.

use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

use rustls::crypto::{CryptoProvider, ring};
use ureq::{
    Agent,
    tls::{Certificate, RootCerts, TlsConfig, TlsProvider},
};

use crate::ImageDownloadError;

/// How long one download may take in all.
const TIMEOUT: Duration = Duration::from_secs(10);

/// The header the requests ask for, so that the servers send an avatar picture and not a web page.
const ACCEPTED: &str = "image/png, image/jpeg, image/webp, image/gif";

/// Returns the HTTP agent that downloads images: HTTPS only, the system's certificate store and a time limit. Connections are reused across downloads.
fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let provider = Arc::new(crypto_provider());
        let tls = TlsConfig::builder().provider(TlsProvider::Rustls).root_certs(system_root_certs()).unversioned_rustls_crypto_provider(provider).build();
        Agent::config_builder().tls_config(tls).https_only(true).timeout_global(Some(TIMEOUT)).user_agent("Rustide").build().new_agent()
    })
}

/// Returns the root certificates of the operating system, which verify the servers' certificates.
fn system_root_certs() -> RootCerts {
    let native = rustls_native_certs::load_native_certs();
    for error in &native.errors {
        tracing::warn!(%error, "a root certificate of the operating system could not be read");
    }
    let certificates: Vec<Certificate<'static>> = native.certs.iter().map(|der| Certificate::from_der(der.as_ref()).to_owned()).collect();
    RootCerts::new_with_certs(&certificates)
}

/// Returns the cryptographic provider of the downloads. The ring provider needs only a C compiler, where the newer default provider needs a macro assembler
/// on Windows; its lack of post-quantum key exchange does not matter for downloading public pictures.
#[expect(deprecated, reason = "the ring provider builds on Windows without a macro assembler, which the newer default provider needs")]
fn crypto_provider() -> CryptoProvider {
    ring::default_provider()
}

/// Downloads the image at `url`, which has to be an HTTPS address, and returns its bytes. The download fails when the image is larger than `max_bytes`.
///
/// This blocks the thread it runs on, so callers keep it off the user interface thread.
///
/// # Errors
///
/// Returns [`ImageDownloadError::NotHttps`] when `url` is not an HTTPS address, [`ImageDownloadError::Refused`] when the server answers with an error status,
/// [`ImageDownloadError::TooLarge`] when the image exceeds `max_bytes`, and [`ImageDownloadError::Failed`] when the request fails otherwise.
pub fn download_image(url: &str, max_bytes: u64) -> Result<Vec<u8>, ImageDownloadError> {
    if !url.starts_with("https://") {
        return Err(ImageDownloadError::NotHttps { url: url.to_owned() });
    }
    let mut response = agent().get(url).header("Accept", ACCEPTED).call().map_err(|error| download_error(url, max_bytes, error))?;
    response.body_mut().with_config().limit(max_bytes).read_to_vec().map_err(|error| download_error(url, max_bytes, error))
}

/// Returns the error that `error` from the network library stands for, with the address and size limit of the download.
#[expect(clippy::wildcard_enum_match_arm, reason = "the error enum of the network library is non-exhaustive; every other error is reported with its text")]
fn download_error(url: &str, max_bytes: u64, error: ureq::Error) -> ImageDownloadError {
    match error {
        ureq::Error::StatusCode(status) => ImageDownloadError::Refused { url: url.to_owned(), status },
        ureq::Error::BodyExceedsLimit(_) => ImageDownloadError::TooLarge { url: url.to_owned(), limit: max_bytes },
        other => ImageDownloadError::Failed { url: url.to_owned(), reason: other.to_string() },
    }
}

#[cfg(test)]
#[path = "../tests/unit/image_download.rs"]
mod tests;
