//! Shared HTTP client setup. Each caller configures its own redirect and credential policy.

use reqwest::{Client, ClientBuilder};

pub fn builder() -> ClientBuilder {
    let builder = Client::builder();
    #[cfg(all(feature = "tls-native", not(target_os = "android")))]
    {
        builder.tls_backend_native()
    }
    #[cfg(all(
        feature = "tls-rustls",
        any(target_os = "android", not(feature = "tls-native"))
    ))]
    {
        static INSTALL: std::sync::Once = std::sync::Once::new();
        INSTALL.call_once(|| {
            // Ring is intentionally selected to build with the Android NDK alone.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        });
        // The Mozilla roots in X.509 form are needed by reqwest's certificate API.
        static ROOTS: std::sync::OnceLock<Vec<reqwest::Certificate>> = std::sync::OnceLock::new();
        let roots = ROOTS.get_or_init(|| {
            webpki_root_certs::TLS_SERVER_ROOT_CERTS
                .iter()
                .map(|der| {
                    reqwest::Certificate::from_der(der.as_ref()).expect("valid Mozilla root")
                })
                .collect()
        });
        builder
            .tls_backend_rustls()
            .tls_certs_only(roots.iter().cloned())
    }
    #[cfg(not(any(
        all(feature = "tls-native", not(target_os = "android")),
        feature = "tls-rustls"
    )))]
    {
        builder
    }
}
