//! Starts the real binary. `cargo test` builds each crate's features into one
//! graph too, so this also catches what only fails when `main` runs.

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// kube and object_store enable different rustls crypto providers. Unless one
/// is installed at start-up, building the Kubernetes client panics.
#[test]
fn the_operator_builds_its_kubernetes_client_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let kubeconfig = dir.path().join("config");
    // Nothing has to answer: the client is built before the first request.
    std::fs::write(
        &kubeconfig,
        r#"
apiVersion: v1
kind: Config
current-context: test
clusters: [{name: test, cluster: {server: "https://127.0.0.1:1"}}]
users: [{name: test, user: {token: test}}]
contexts: [{name: test, context: {cluster: test, user: test}}]
"#,
    )
    .unwrap();

    let mut operator = Command::new(env!("CARGO_BIN_EXE_kafka-backup-operator"))
        .env("KUBECONFIG", &kubeconfig)
        .env_remove("KUBERNETES_SERVICE_HOST")
        .env_remove("BACKUP_JOB_IMAGE")
        .env("RUST_LOG", "info")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    let (tx, rx) = mpsc::channel();
    let stdout = operator.stdout.take().unwrap();
    std::thread::spawn(move || {
        let connected = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .any(|line| line.contains("Connected to Kubernetes API server"));
        let _ = tx.send(connected);
    });
    let connected = rx.recv_timeout(Duration::from_secs(30)).unwrap_or(false);
    let _ = operator.kill();
    let mut stderr = String::new();
    let _ = operator.stderr.take().unwrap().read_to_string(&mut stderr);
    let _ = operator.wait();

    assert!(connected, "the operator did not start: {stderr}");
}
