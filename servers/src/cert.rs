//! Certificates. One that the system vouches for is good, as in a browser. For the others, such as those a NAS has made
//! itself, a person compares the fingerprint once, and from then on only this very certificate counts.
use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, Error, SignatureScheme};
use sha2::{Digest as _, Sha256};

use crate::Problem;

/// As browsers and storage boxes show it.
fn fingerprint(cert: &CertificateDer<'_>) -> String {
    let bytes = Sha256::digest(cert.as_ref());
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(":")
}

#[derive(Debug)]
pub struct Check {
    system: Arc<dyn ServerCertVerifier>,
    /// The fingerprint a person has said yes to.
    known: Option<String>,
    /// One that nobody vouches for and that a person may look at.
    shown: Mutex<Option<String>>,
}

impl Check {
    /// The check, and the settings for connections that use it.
    pub fn new(known: Option<&str>) -> Result<(Arc<Self>, ClientConfig), Problem> {
        let wrong = |e: Error| Problem::Other(e.to_string());
        let crypto = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let system = Arc::new(rustls_platform_verifier::Verifier::new(crypto.clone()).map_err(wrong)?);
        Self::with(system, crypto, known)
    }

    fn with(
        system: Arc<dyn ServerCertVerifier>,
        crypto: Arc<CryptoProvider>,
        known: Option<&str>,
    ) -> Result<(Arc<Self>, ClientConfig), Problem> {
        let check = Arc::new(Self { system, known: known.map(Into::into), shown: Mutex::new(None) });
        let config = ClientConfig::builder_with_provider(crypto).with_safe_default_protocol_versions();
        let config = config.map_err(|e| Problem::Other(e.to_string()))?;
        let config = config.dangerous().with_custom_certificate_verifier(check.clone()).with_no_client_auth();
        Ok((check, config))
    }

    /// What a person has to be asked, if the connection failed because of the certificate.
    pub fn question(&self) -> Option<Problem> {
        let fingerprint = self.shown.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
        let key = fingerprint.clone();
        Some(match &self.known {
            Some(before) => Problem::KeyChanged { before: before.clone(), key, fingerprint },
            None => Problem::NewKey { key, fingerprint },
        })
    }
}

impl ServerCertVerifier for Check {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        between: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let shown = fingerprint(cert);
        if self.known.as_ref() == Some(&shown) {
            return Ok(ServerCertVerified::assertion());
        }
        self.system.verify_server_cert(cert, between, name, ocsp, now).inspect_err(|why| {
            // One that was taken back by whoever made it is no question for anybody.
            if !matches!(why, Error::InvalidCertificate(CertificateError::Revoked)) {
                *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = Some(shown);
            }
        })
    }

    // That the server really has the key of the certificate is always checked.
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.system.verify_tls12_signature(message, cert, signed)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.system.verify_tls13_signature(message, cert, signed)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.system.supported_verify_schemes()
    }
}
