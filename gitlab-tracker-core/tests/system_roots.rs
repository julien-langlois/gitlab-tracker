//! A GitLab signed by a certificate authority of the machine (a company's own
//! CA, a TLS-inspecting proxy) is trusted, as the browser trusts it: the token
//! clients read the system's store, not only the public roots built in.
//!
//! Its own test binary: `SSL_CERT_FILE` stands for the system's store here,
//! and the environment is the process's.

use std::sync::Arc;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A throwaway CA, and a certificate for `localhost` it signed.
fn pki() -> (String, rustls::pki_types::CertificateDer<'static>, KeyPair) {
    let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(DnType::CommonName, "gitlab-tracker test CA");
    let ca_key = KeyPair::generate().unwrap();
    let ca_cert = ca.self_signed(&ca_key).unwrap();
    let issuer = Issuer::new(ca, ca_key);
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["localhost".to_string()])
        .unwrap()
        .signed_by(&leaf_key, &issuer)
        .unwrap();
    (ca_cert.pem(), leaf.der().clone(), leaf_key)
}

#[tokio::test]
async fn a_server_signed_by_a_ca_of_the_system_store_is_trusted() {
    let (ca_pem, leaf, leaf_key) = pki();
    let dir = std::env::temp_dir().join(format!("gt-roots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ca_file = dir.join("ca.pem");
    std::fs::write(&ca_file, ca_pem).unwrap();
    // Read by the native-roots loader in place of the platform's store.
    std::env::set_var("SSL_CERT_FILE", &ca_file);

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![leaf],
            rustls::pki_types::PrivateKeyDer::Pkcs8(leaf_key.serialize_der().into()),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(sock).await.unwrap();
        let mut buf = vec![0u8; 4096];
        let _ = tls.read(&mut buf).await.unwrap();
        tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await
            .unwrap();
        tls.shutdown().await.ok();
    });

    let client = gitlab_tracker_core::http::token_client(std::time::Duration::from_secs(10));
    let answer = client
        .get(format!("https://localhost:{port}/api/v4/version"))
        .send()
        .await
        .expect("the CA of the system's store is trusted");
    assert_eq!(answer.status(), 200);
    assert_eq!(answer.text().await.unwrap(), "ok");
    server.await.unwrap();
    std::fs::remove_dir_all(&dir).ok();
}
