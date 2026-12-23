//! Keeps upstray to one process per session, using a D-Bus name as the lock.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const NAME: &str = "com.upstray.app";
const PATH: &str = "/com/upstray/app";

static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);

/// Whether another launch asked for the window since the last call.
pub fn take_show_request() -> bool {
    SHOW_REQUESTED.swap(false, Ordering::Relaxed)
}

struct Instance;

#[zbus::interface(name = "com.upstray.app")]
impl Instance {
    fn show(&self) {
        SHOW_REQUESTED.store(true, Ordering::Relaxed);
    }
}

pub enum Claim {
    /// This is the only instance for as long as the connection is held.
    Primary(zbus::Connection),
    /// Another instance is running and has been asked to show its window.
    AlreadyRunning,
}

pub async fn claim() -> zbus::Result<Claim> {
    let primary = zbus::connection::Builder::session()?
        .serve_at(PATH, Instance)?
        .name(NAME)?
        // zbus permits it by default, and a later launch would take the name.
        .allow_name_replacements(false)
        .build()
        .await;
    match primary {
        Ok(connection) => Ok(Claim::Primary(connection)),
        Err(zbus::Error::NameTaken) => {
            let connection = zbus::Connection::session().await?;
            let show = connection.call_method(Some(NAME), PATH, Some(NAME), "Show", &());
            match tokio::time::timeout(Duration::from_secs(2), show).await {
                Ok(reply) => drop(reply?),
                Err(_) => tracing::warn!("The running instance did not respond"),
            }
            Ok(Claim::AlreadyRunning)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Runs `body` in a child copy of the named test that has a session bus and
    /// runtime directory of its own, so tests reach neither the user's desktop
    /// nor each other's files.
    pub fn on_private_bus(test: &str, body: impl std::future::Future<Output = ()>) {
        const CHILD: &str = "UPSTRAY_TEST_PRIVATE_BUS";
        if std::env::var_os(CHILD).is_some() {
            let rt = tokio::runtime::Runtime::new().expect("runtime");
            return rt.block_on(body);
        }
        let runtime_dir = std::env::temp_dir().join(format!(
            "upstray-{}-{}",
            std::process::id(),
            test.replace("::", "-")
        ));
        std::fs::create_dir(&runtime_dir).expect("runtime directory");
        let output = std::process::Command::new("dbus-run-session")
            .arg("--")
            .arg(std::env::current_exe().expect("test binary"))
            .args(["--exact", test])
            .env(CHILD, "1")
            .env("XDG_RUNTIME_DIR", &runtime_dir)
            .output()
            .expect("dbus-run-session");
        std::fs::remove_dir_all(&runtime_dir).expect("remove runtime directory");
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn second_claim_defers_to_the_first() {
        on_private_bus("instance::tests::second_claim_defers_to_the_first", async {
            let first = claim().await.expect("first claim");
            assert!(matches!(first, Claim::Primary(_)));
            assert!(!take_show_request());
            let second = claim().await.expect("second claim");
            assert!(matches!(second, Claim::AlreadyRunning));
            assert!(take_show_request());
        });
    }
}
