pub mod backend;
pub mod config;
pub mod instance;
pub mod notifier;
pub mod placement;
pub mod poller;
#[cfg(test)]
mod qml_tests;
pub mod ups_state;

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("upstray/cpp/app.h");
        fn run_qapplication();
    }
}

fn main() {
    tracing_subscriber::fmt::init();
    tracing::info!("Starting UpsTray");

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_time()
        .enable_io()
        .build()
        .expect("Failed to create tokio runtime");
    backend::RUNTIME
        .set(rt.handle().clone())
        .expect("Failed to set RUNTIME");

    // Held until exit: dropping the connection releases the name.
    // Bounded, so that an unresponsive bus cannot keep the app from starting.
    let limit = std::time::Duration::from_secs(5);
    let claim = rt.block_on(async { tokio::time::timeout(limit, instance::claim()).await });
    let _instance = match claim {
        Ok(Ok(instance::Claim::Primary(connection))) => Some(connection),
        Ok(Ok(instance::Claim::AlreadyRunning)) => {
            tracing::info!("UpsTray is already running; asked it to show its window");
            return;
        }
        Ok(Err(e)) => {
            tracing::warn!("Cannot check for a running instance: {}", e);
            None
        }
        Err(_) => {
            tracing::warn!("Timed out checking for a running instance");
            None
        }
    };

    rt.spawn(placement::install());

    let config = config::load_config();
    let host = config.server.host;
    let port = config.server.port;
    let ups_name = config.server.ups_name;
    let poll_interval = config.general.poll_interval();
    // Set before the poller starts: its first poll can raise an alarm before
    // QML has loaded.
    notifier::NOTIFICATIONS_ENABLED.store(
        config.notifications.enabled,
        std::sync::atomic::Ordering::Relaxed,
    );

    let (state_tx, state_rx) = tokio::sync::watch::channel(ups_state::UpsState::default());
    backend::STATE_RX
        .set(std::sync::Mutex::new(state_rx))
        .expect("Failed to set STATE_RX");

    let (config_tx, config_rx) = tokio::sync::watch::channel((host, port, ups_name));
    backend::CONFIG_TX
        .set(config_tx)
        .expect("Failed to set CONFIG_TX");

    // Poll on a separate thread since QApplication handles the main thread
    std::thread::spawn(move || {
        rt.block_on(poller::run_polling_loop(state_tx, config_rx, poll_interval));
    });

    // Start the app using our C++ wrapper which initializes QApplication instead of QGuiApplication
    ffi::run_qapplication();
}
