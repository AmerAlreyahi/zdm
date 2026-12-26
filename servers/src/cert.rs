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
    /// One a person has to look at: its fingerprint, and what is to be remembered after a yes.
    shown: Mutex<Option<(String, String)>>,
}

/// Remembered instead of a fingerprint when somebody has said yes to a change to a certificate the system vouches for.
/// Such ones are renewed every few weeks, and nobody should be asked each time.
const SYSTEM: &str = "system";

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
        let check = Arc::new(Self {
            system,
            known: known.filter(|k| *k != SYSTEM).map(Into::into),
            shown: Mutex::new(None),
        });
        let config = ClientConfig::builder_with_provider(crypto).with_safe_default_protocol_versions();
        let config = config.map_err(|e| Problem::Other(e.to_string()))?;
        let config = config.dangerous().with_custom_certificate_verifier(check.clone()).with_no_client_auth();
        Ok((check, config))
    }

    /// What a person has to be asked, if the connection failed because of the certificate.
    pub fn question(&self) -> Option<Problem> {
        let (fingerprint, key) = self.shown.lock().unwrap_or_else(PoisonError::into_inner).clone()?;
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
        let system = self.system.verify_server_cert(cert, between, name, ocsp, now);
        // One that was taken back by whoever made it is no question for anybody.
        if matches!(system, Err(Error::InvalidCertificate(CertificateError::Revoked))) {
            return system;
        }
        let vouched = system.is_ok();
        if vouched && self.known.is_none() {
            return system;
        }
        // Another one than remembered stops the connection, also if somebody vouches for it.
        let remember = if vouched { SYSTEM.to_string() } else { shown.clone() };
        *self.shown.lock().unwrap_or_else(PoisonError::into_inner) = Some((shown, remember));
        match system {
            Ok(_) => Err(Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure)),
            refused => refused,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Vouches for everything, or for nothing.
    #[derive(Debug)]
    struct Says(Result<(), CertificateError>);

    impl ServerCertVerifier for Says {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, Error> {
            self.0.clone().map(|()| ServerCertVerified::assertion()).map_err(Error::InvalidCertificate)
        }

        fn verify_tls12_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            unreachable!()
        }

        fn verify_tls13_signature(
            &self,
            _: &[u8],
            _: &CertificateDer<'_>,
            _: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            unreachable!()
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            Vec::new()
        }
    }

    #[test]
    fn z27_only_the_remembered_certificate_counts() {
        let cert = CertificateDer::from(vec![1, 2, 3]);
        let mine = fingerprint(&cert);
        // Whether it is taken, and what a person is asked to remember.
        let look = |system: Result<(), CertificateError>, known: Option<&str>| {
            let check = Check {
                system: Arc::new(Says(system)),
                known: known.filter(|k| *k != SYSTEM).map(Into::into),
                shown: Mutex::new(None),
            };
            let name = ServerName::try_from("nas.example").unwrap();
            let taken = check.verify_server_cert(&cert, &[], &name, &[], UnixTime::now()).is_ok();
            let asks = check.question().map(|question| match question {
                Problem::NewKey { key, .. } => ("new", key),
                Problem::KeyChanged { key, .. } => ("changed", key),
                other => panic!("{other:?}"),
            });
            (taken, asks)
        };
        let unknown = || Err(CertificateError::UnknownIssuer);
        assert_eq!(look(Ok(()), None), (true, None));
        assert_eq!(look(unknown(), None), (false, Some(("new", mine.clone()))));
        assert_eq!(look(unknown(), Some(&mine)), (true, None));
        assert_eq!(look(unknown(), Some("other")), (false, Some(("changed", mine.clone()))));
        // Somebody vouches for it, but it is not the one that was remembered.
        assert_eq!(look(Ok(()), Some("other")), (false, Some(("changed", SYSTEM.into()))));
        // After a yes to that, the system decides again.
        assert_eq!(look(Ok(()), Some(SYSTEM)), (true, None));
        assert_eq!(look(unknown(), Some(SYSTEM)), (false, Some(("new", mine))));
        assert_eq!(look(Err(CertificateError::Revoked), None), (false, None));
    }
}
