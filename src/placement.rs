//! Opens the window in the bottom right corner on KDE Plasma.
//!
//! Wayland does not let a window choose its own position, so the compositor has
//! to do it: a small script is loaded into KWin for as long as upstray runs.

use std::time::Duration;
use zbus::Connection;

const PLUGIN: &str = "upstray-placement";
const SCRIPT: &str = include_str!("placement.js");

const KWIN: &str = "org.kde.KWin";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPTING: &str = "org.kde.kwin.Scripting";

/// Loads the script. Without KWin the window opens wherever the window manager
/// puts it.
pub async fn install() {
    if let Err(e) = load().await {
        tracing::info!("Window placement left to the window manager: {}", e);
    }
}

async fn load() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let connection = Connection::session().await?;
    // One left behind by a crash would make loadScript refuse the name.
    unload(&connection).await?;

    // KWin takes a path and reads the file itself.
    let dir = dirs::runtime_dir().ok_or("no runtime directory")?;
    let path = dir.join("upstray-placement.js");
    tokio::task::spawn_blocking({
        let path = path.clone();
        move || std::fs::write(path, SCRIPT)
    })
    .await??;

    let path = path.to_str().ok_or("runtime directory is not UTF-8")?;
    let reply = connection
        .call_method(Some(KWIN), SCRIPTING_PATH, Some(SCRIPTING), "loadScript", &(path, PLUGIN))
        .await?;
    let id: i32 = reply.body().deserialize()?;
    if id < 0 {
        return Err("KWin refused the script".into());
    }
    // Scripting.start would also run any script another program has loaded.
    let script = format!("{SCRIPTING_PATH}/Script{id}");
    connection
        .call_method(Some(KWIN), script.as_str(), Some("org.kde.kwin.Script"), "run", &())
        .await?;
    Ok(())
}

async fn unload(connection: &Connection) -> zbus::Result<()> {
    connection
        .call_method(Some(KWIN), SCRIPTING_PATH, Some(SCRIPTING), "unloadScript", &(PLUGIN,))
        .await?;
    Ok(())
}

/// Takes the script out of KWin again. Bounded, so it cannot block quitting.
pub async fn remove() {
    let work = async { unload(&Connection::session().await?).await };
    match tokio::time::timeout(Duration::from_secs(1), work).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::debug!("No window placement to remove: {}", e),
        Err(_) => tracing::warn!("Timed out removing window placement"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Calls = Arc<Mutex<Vec<String>>>;

    struct Scripting {
        calls: Calls,
        id: i32,
    }

    #[zbus::interface(name = "org.kde.kwin.Scripting")]
    impl Scripting {
        #[zbus(name = "loadScript")]
        fn load_script(&self, path: String, plugin: String) -> i32 {
            assert_eq!(std::fs::read_to_string(path).expect("script file"), SCRIPT);
            self.calls.lock().unwrap().push(format!("load {plugin}"));
            self.id
        }

        #[zbus(name = "unloadScript")]
        fn unload_script(&self, plugin: String) -> bool {
            self.calls.lock().unwrap().push(format!("unload {plugin}"));
            true
        }

        #[zbus(name = "start")]
        fn start(&self) {
            self.calls.lock().unwrap().push("start every script".to_string());
        }
    }

    struct Script(Calls);

    #[zbus::interface(name = "org.kde.kwin.Script")]
    impl Script {
        #[zbus(name = "run")]
        fn run(&self) {
            self.0.lock().unwrap().push("run 7".to_string());
        }
    }

    async fn fake_kwin(id: i32) -> (Connection, Calls) {
        let calls = Calls::default();
        let scripting = Scripting {
            calls: calls.clone(),
            id,
        };
        let connection = zbus::connection::Builder::session()
            .unwrap()
            .serve_at(SCRIPTING_PATH, scripting)
            .unwrap()
            .serve_at("/Scripting/Script7", Script(calls.clone()))
            .unwrap()
            .name(KWIN)
            .unwrap()
            .build()
            .await
            .expect("fake KWin");
        (connection, calls)
    }

    #[test]
    fn runs_only_its_own_script_and_unloads_it() {
        let name = "placement::tests::runs_only_its_own_script_and_unloads_it";
        crate::instance::tests::on_private_bus(name, async {
            let (_kwin, calls) = fake_kwin(7).await;
            load().await.expect("loaded");
            remove().await;
            assert_eq!(
                *calls.lock().unwrap(),
                [
                    "unload upstray-placement",
                    "load upstray-placement",
                    "run 7",
                    "unload upstray-placement",
                ]
            );
        });
    }

    #[test]
    fn a_refused_script_is_an_error() {
        let name = "placement::tests::a_refused_script_is_an_error";
        crate::instance::tests::on_private_bus(name, async {
            let (_kwin, _calls) = fake_kwin(-1).await;
            let error = load().await.expect_err("refused");
            assert_eq!(error.to_string(), "KWin refused the script");
        });
    }
}
