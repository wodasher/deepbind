//! Minimal HTTPS GET with the system certificates and the proxy from the
//! environment, used by the updater.

use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig};

/// Largest response accepted (the executable is a few MB).
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// GETs an `https://` URL and returns the body of a 200 response.
pub fn get(url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .user_agent(concat!("Deepbind/", env!("CARGO_PKG_VERSION")))
        .tls_config(
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(600)))
        .build()
        .into();
    let mut request = agent.get(url);
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let mut response = request.call().map_err(|e| match e {
        ureq::Error::StatusCode(s) => format!("HTTP {s}"),
        e => format!("request failed: {e}"),
    })?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|e| format!("download interrupted: {e}"))
}
