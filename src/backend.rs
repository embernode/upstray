use crate::ups_state::UpsState;
use std::sync::{Mutex, OnceLock};
use tokio::sync::watch;

pub static STATE_RX: OnceLock<Mutex<watch::Receiver<UpsState>>> = OnceLock::new();
pub static CONFIG_TX: OnceLock<watch::Sender<(String, u16, String)>> = OnceLock::new();
pub static RUNTIME: OnceLock<tokio::runtime::Handle> = OnceLock::new();
const UNAVAILABLE: &str = "—";

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, status_text)]
        #[qproperty(QString, power_state)]
        #[qproperty(bool, on_battery)]
        #[qproperty(QString, battery_charge)]
        #[qproperty(QString, icon_name)]
        #[qproperty(QString, runtime_text)]
        #[qproperty(QString, input_voltage)]
        #[qproperty(QString, output_voltage)]
        #[qproperty(QString, load_percentage)]
        #[qproperty(QString, power_watts)]
        #[qproperty(QString, temperature)]
        #[qproperty(QString, manufacturer_model)]
        #[qproperty(QString, firmware_version)]
        #[qproperty(QString, connection_type)]
        #[qproperty(QString, frequency)]
        #[qproperty(QString, efficiency)]
        #[qproperty(QString, health)]
        #[qproperty(QString, serial_number)]
        // Raw numeric telemetry; -1 / -1.0 means unknown
        #[qproperty(i32, battery_charge_pct)]
        #[qproperty(f64, load_pct)]
        #[qproperty(i32, runtime_minutes)]
        // Settings state
        #[qproperty(QString, nut_host)]
        #[qproperty(QString, nut_port)]
        #[qproperty(QString, ups_name)]
        #[qproperty(QString, available_ups)]
        #[qproperty(bool, autostart_enabled)]
        #[qproperty(bool, notifications_enabled)]
        type Backend = super::BackendRust;

        #[qinvokable]
        fn init(self: Pin<&mut Backend>);

        #[qinvokable]
        fn quit(self: Pin<&mut Backend>);

        #[qinvokable]
        fn refresh(self: Pin<&mut Backend>);

        /// Emitted when a second launch asks this instance to show its window.
        #[qsignal]
        fn show_requested(self: Pin<&mut Backend>);

        /// Returns the reason the settings were refused, or an empty string.
        #[qinvokable]
        fn save_network_settings(self: Pin<&mut Backend>, host: QString, port: QString)
            -> QString;

        #[qinvokable]
        fn save_ups_name(self: Pin<&mut Backend>, name: QString);

        #[qinvokable]
        fn set_autostart(self: Pin<&mut Backend>, enabled: bool);

        #[qinvokable]
        fn set_notifications(self: Pin<&mut Backend>, enabled: bool);
    }
}

pub struct BackendRust {
    status_text: cxx_qt_lib::QString,
    power_state: cxx_qt_lib::QString,
    on_battery: bool,
    battery_charge: cxx_qt_lib::QString,
    icon_name: cxx_qt_lib::QString,
    runtime_text: cxx_qt_lib::QString,
    input_voltage: cxx_qt_lib::QString,
    output_voltage: cxx_qt_lib::QString,
    load_percentage: cxx_qt_lib::QString,
    power_watts: cxx_qt_lib::QString,
    temperature: cxx_qt_lib::QString,
    manufacturer_model: cxx_qt_lib::QString,
    firmware_version: cxx_qt_lib::QString,
    connection_type: cxx_qt_lib::QString,
    frequency: cxx_qt_lib::QString,
    efficiency: cxx_qt_lib::QString,
    health: cxx_qt_lib::QString,
    serial_number: cxx_qt_lib::QString,
    // Raw numeric telemetry; -1 / -1.0 means unknown
    battery_charge_pct: i32,
    load_pct: f64,
    runtime_minutes: i32,
    // Settings
    nut_host: cxx_qt_lib::QString,
    nut_port: cxx_qt_lib::QString,
    ups_name: cxx_qt_lib::QString,
    available_ups: cxx_qt_lib::QString,
    autostart_enabled: bool,
    notifications_enabled: bool,
}

impl Default for BackendRust {
    fn default() -> Self {
        Self {
            status_text: cxx_qt_lib::QString::from("Initializing..."),
            power_state: cxx_qt_lib::QString::from("disconnected"),
            on_battery: false,
            battery_charge: cxx_qt_lib::QString::from("?"),
            icon_name: cxx_qt_lib::QString::from("battery-missing"),
            runtime_text: cxx_qt_lib::QString::from(UNAVAILABLE),
            input_voltage: cxx_qt_lib::QString::from(UNAVAILABLE),
            output_voltage: cxx_qt_lib::QString::from(UNAVAILABLE),
            load_percentage: cxx_qt_lib::QString::from(UNAVAILABLE),
            power_watts: cxx_qt_lib::QString::from(UNAVAILABLE),
            temperature: cxx_qt_lib::QString::from(UNAVAILABLE),
            manufacturer_model: cxx_qt_lib::QString::from(UNAVAILABLE),
            firmware_version: cxx_qt_lib::QString::from(UNAVAILABLE),
            connection_type: cxx_qt_lib::QString::from(UNAVAILABLE),
            frequency: cxx_qt_lib::QString::from(UNAVAILABLE),
            efficiency: cxx_qt_lib::QString::from(UNAVAILABLE),
            health: cxx_qt_lib::QString::from(""),
            serial_number: cxx_qt_lib::QString::from(UNAVAILABLE),
            battery_charge_pct: -1,
            load_pct: -1.0,
            runtime_minutes: -1,
            nut_host: cxx_qt_lib::QString::from("localhost"),
            nut_port: cxx_qt_lib::QString::from("3493"),
            ups_name: cxx_qt_lib::QString::from(""),
            available_ups: cxx_qt_lib::QString::from(""),
            autostart_enabled: false,
            notifications_enabled: true,
        }
    }
}

impl ffi::Backend {
    pub fn init(mut self: std::pin::Pin<&mut Self>) {
        let config = crate::config::load_config();
        let autostart = crate::config::autostart_path().exists();
        self.as_mut()
            .set_nut_host(cxx_qt_lib::QString::from(&config.server.host));
        self.as_mut()
            .set_nut_port(cxx_qt_lib::QString::from(&config.server.port.to_string()));
        self.as_mut()
            .set_ups_name(cxx_qt_lib::QString::from(&config.server.ups_name));
        self.as_mut().set_autostart_enabled(autostart);
        self.as_mut()
            .set_notifications_enabled(config.notifications.enabled);
    }

    pub fn quit(self: std::pin::Pin<&mut Self>) {
        tracing::info!("Quit requested from QML");
        if let Some(runtime) = RUNTIME.get() {
            // Nothing else would ever close these: their ids die with the process.
            runtime.block_on(crate::notifier::close_all());
            runtime.block_on(crate::placement::remove());
        }
        std::process::exit(0);
    }

    pub fn refresh(mut self: std::pin::Pin<&mut Self>) {
        if crate::instance::take_show_request() {
            self.as_mut().show_requested();
        }

        let rx_mutex = match STATE_RX.get() {
            Some(m) => m,
            None => return,
        };
        let mut rx = match rx_mutex.lock() {
            Ok(rx) => rx,
            Err(e) => {
                tracing::error!("STATE_RX lock poisoned: {}", e);
                return;
            }
        };

        // Skip refresh if the poller hasn't pushed new data
        if !rx.has_changed().unwrap_or(false) {
            return;
        }

        let state = rx.borrow_and_update().clone();
        drop(rx); // Release lock before doing work

        let status_str = if !state.connection_ok {
            "Disconnected".to_string()
        } else if state.name.is_empty() {
            "Connecting...".to_string()
        } else {
            state.status.to_string()
        };

        self.as_mut()
            .set_status_text(cxx_qt_lib::QString::from(&status_str));
        self.as_mut()
            .set_health(cxx_qt_lib::QString::from(state.health()));
        self.as_mut()
            .set_power_state(cxx_qt_lib::QString::from(state.power_state().as_str()));
        self.as_mut().set_on_battery(state.on_battery());

        // Filtered before the cast so the string and the numeric property agree
        // about whether a reading exists: `f64::NAN as i32` is 0, which would
        // otherwise show a confident "0%" in the tray tooltip.
        let charge = state
            .battery_charge
            .filter(|c| c.is_finite())
            .map(|c| c as i32);
        let charge_str = match charge {
            Some(c) if state.connection_ok => c.to_string(),
            _ => "?".to_string(),
        };
        self.as_mut()
            .set_battery_charge(cxx_qt_lib::QString::from(&charge_str));
        self.as_mut()
            .set_battery_charge_pct(match state.battery_charge {
                Some(c) if state.connection_ok && c.is_finite() => (c as i32).clamp(0, 100),
                _ => -1,
            });

        let icon = if !state.connection_ok || state.name.is_empty() {
            "battery-missing"
        } else if state
            .status
            .flags
            .contains(&crate::ups_state::StatusFlag::LowBattery)
        {
            "battery-low"
        } else if state
            .status
            .flags
            .contains(&crate::ups_state::StatusFlag::OnBattery)
        {
            "battery-caution"
        } else if state
            .status
            .flags
            .contains(&crate::ups_state::StatusFlag::Charging)
        {
            "battery-charging"
        } else if charge.map_or(false, |c| c > 80) {
            "battery-full"
        } else {
            "battery-good"
        };
        self.as_mut().set_icon_name(cxx_qt_lib::QString::from(icon));

        let runtime_str = if let Some(secs) = state.battery_runtime_secs {
            format!("{} min", secs / 60)
        } else {
            UNAVAILABLE.to_string()
        };
        self.as_mut()
            .set_runtime_text(cxx_qt_lib::QString::from(&runtime_str));
        self.as_mut().set_runtime_minutes(
            state
                .battery_runtime_secs
                .map_or(-1, |secs| (secs / 60).min(i32::MAX as u64) as i32),
        );

        self.as_mut().set_input_voltage(cxx_qt_lib::QString::from(
            &state
                .input_voltage
                .map(|v| format!("{:.1} V", v))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));

        self.as_mut().set_output_voltage(cxx_qt_lib::QString::from(
            &state
                .output_voltage
                .map(|v| format!("{:.1} V", v))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));

        self.as_mut().set_load_percentage(cxx_qt_lib::QString::from(
            &state
                .ups_load
                .map(|l| format!("{:.0}%", l))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));
        self.as_mut().set_load_pct(
            state
                .ups_load
                .filter(|l| l.is_finite())
                .map_or(-1.0, |l| l.clamp(0.0, 100.0)),
        );

        self.as_mut().set_power_watts(cxx_qt_lib::QString::from(
            &state
                .power_watts
                .map(|w| format!("{:.0} W", w))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));

        self.as_mut().set_temperature(cxx_qt_lib::QString::from(
            &state
                .temperature
                .map(|t| format!("{:.1}°C", t))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));

        let mfr = state.manufacturer.unwrap_or_default();
        let model = state.model.unwrap_or_default();
        let mut combined = format!("{} {}", mfr, model).trim().to_string();
        if combined.is_empty() {
            combined = state.name.clone();
        }
        self.as_mut()
            .set_manufacturer_model(cxx_qt_lib::QString::from(&combined));

        self.as_mut()
            .set_firmware_version(cxx_qt_lib::QString::from(
                &state
                    .firmware_version
                    .unwrap_or_else(|| UNAVAILABLE.to_string()),
            ));
        self.as_mut().set_serial_number(cxx_qt_lib::QString::from(
            &state.serial.unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));
        self.as_mut().set_connection_type(cxx_qt_lib::QString::from(
            &state
                .connection_type
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));
        self.as_mut().set_frequency(cxx_qt_lib::QString::from(
            &state
                .frequency
                .map(|v| format!("{:.1} Hz", v))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));
        self.as_mut().set_efficiency(cxx_qt_lib::QString::from(
            &state
                .efficiency
                .map(|v| format!("{:.0}%", v))
                .unwrap_or_else(|| UNAVAILABLE.to_string()),
        ));

        let available = if state.connection_ok {
            state.available_ups.join(",")
        } else {
            String::new()
        };
        self.as_mut()
            .set_available_ups(cxx_qt_lib::QString::from(&available));
    }

    pub fn save_network_settings(
        mut self: std::pin::Pin<&mut Self>,
        host: cxx_qt_lib::QString,
        port: cxx_qt_lib::QString,
    ) -> cxx_qt_lib::QString {
        let (host_str, port_num) =
            match crate::config::parse_endpoint(&host.to_string(), &port.to_string()) {
                Ok(endpoint) => endpoint,
                Err(reason) => return cxx_qt_lib::QString::from(reason),
            };

        if let Err(e) = crate::config::save_config(&host_str, port_num) {
            tracing::error!("Failed to save network settings: {}", e);
            return cxx_qt_lib::QString::from(&format!("Could not save settings: {e}"));
        }
        tracing::info!("Network settings saved: {}:{}", host_str, port_num);

        // Notify the poller to reconnect with new settings, preserving the
        // configured UPS name (save_config left it untouched on disk).
        let ups_name = crate::config::load_config().server.ups_name;
        if let Some(tx) = CONFIG_TX.get() {
            let _ = tx.send((host_str.clone(), port_num, ups_name));
        }

        self.as_mut()
            .set_nut_host(cxx_qt_lib::QString::from(&host_str));
        self.as_mut()
            .set_nut_port(cxx_qt_lib::QString::from(&port_num.to_string()));
        cxx_qt_lib::QString::default()
    }

    pub fn save_ups_name(mut self: std::pin::Pin<&mut Self>, name: cxx_qt_lib::QString) {
        let name_str = name.to_string();

        match crate::config::save_ups_name(&name_str) {
            Ok(_) => tracing::info!("UPS name saved: '{}'", name_str),
            Err(e) => {
                tracing::error!("Failed to save UPS name: {}", e);
                return;
            }
        }

        // Notify the poller to reconnect against the newly selected UPS.
        let config = crate::config::load_config();
        if let Some(tx) = CONFIG_TX.get() {
            let _ = tx.send((config.server.host, config.server.port, name_str.clone()));
        }

        self.as_mut()
            .set_ups_name(cxx_qt_lib::QString::from(&name_str));
    }

    pub fn set_autostart(mut self: std::pin::Pin<&mut Self>, enabled: bool) {
        if let Err(e) = crate::config::set_autostart(enabled) {
            tracing::error!("Failed to set autostart: {}", e);
            return;
        }
        tracing::info!("Autostart set to: {}", enabled);
        self.as_mut().set_autostart_enabled(enabled);
    }

    pub fn set_notifications(mut self: std::pin::Pin<&mut Self>, enabled: bool) {
        use std::sync::atomic::Ordering;
        if let Err(e) = crate::config::set_notifications_config(enabled) {
            tracing::error!("Failed to save notification setting: {}", e);
            return;
        }
        crate::notifier::NOTIFICATIONS_ENABLED.store(enabled, Ordering::Relaxed);
        self.as_mut().set_notifications_enabled(enabled);
        tracing::info!("Notifications set to: {}", enabled);
    }
}
