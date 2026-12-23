use std::time::Instant;
use tokio::sync::watch;
use tokio::time::{interval, Duration, MissedTickBehavior};

use rups::tokio::Connection;
use rups::ConfigBuilder;

use crate::notifier;
use crate::ups_state::{StatusFlag, UpsState, UpsStatus};

const NET_TIMEOUT: Duration = Duration::from_secs(10);

pub async fn run_polling_loop(
    state_tx: watch::Sender<UpsState>,
    mut config_rx: watch::Receiver<(String, u16, String)>,
    poll_interval: Duration,
) {
    let (mut host, mut port, mut ups_name_cfg) = config_rx.borrow_and_update().clone();

    let mut poll_interval_timer = interval(poll_interval);
    // The timer is not awaited while disconnected. The default would replay
    // every tick missed during an outage back to back on reconnect.
    poll_interval_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut old_state: Option<UpsState> = None;
    let mut conn_opt: Option<Connection> = None;
    let mut backoff = Duration::from_secs(5);

    // Emit a new state to the UI and fire any notifications its transition warrants,
    // routing every state change (success or failure) through the same bookkeeping.
    let emit = |old_state: &mut Option<UpsState>, new: UpsState| {
        let notifications = notifier::transition_notifications(old_state.as_ref(), &new);
        // Retire alarms that no longer describe the present, so a standing
        // critical notification cannot outlive the problem it reported.
        let dismissals = notifier::transition_dismissals(old_state.as_ref(), &new);
        if !notifications.is_empty() || !dismissals.is_empty() {
            // One task, dismissals first: spawning two lets them race, and a
            // kind that is both retired and re-raised in the same tick must end
            // up raised.
            tokio::spawn(async move {
                notifier::close_notifications(dismissals).await;
                notifier::send_notifications(notifications).await;
            });
        }
        let _ = state_tx.send(new.clone());
        *old_state = next_baseline(old_state.take(), new);
    };

    loop {
        if conn_opt.is_none() {
            let nut_host: rups::Host = match (host.clone(), port).try_into() {
                Ok(h) => h,
                Err(e) => {
                    tracing::error!("Invalid NUT host '{}:{}': {}", host, port, e);
                    emit(&mut old_state, UpsState::default());

                    tokio::select! {
                        _ = tokio::time::sleep(backoff) => {},
                        Ok(()) = config_rx.changed() => {
                            let cfg = config_rx.borrow_and_update();
                            let same_ups = *cfg == (host, port, ups_name_cfg);
                            old_state = after_config_change(old_state.take(), same_ups);
                            host = cfg.0.clone();
                            port = cfg.1;
                            ups_name_cfg = cfg.2.clone();
                            backoff = Duration::from_secs(5);
                        },
                    }
                    backoff = std::cmp::min(backoff * 2, Duration::from_secs(60));
                    continue;
                }
            };
            let config = ConfigBuilder::new().with_host(nut_host).build();

            let conn = match tokio::time::timeout(NET_TIMEOUT, Connection::new(&config)).await {
                Ok(Ok(c)) => Some(c),
                Ok(Err(e)) => {
                    tracing::error!(
                        "Failed to connect to NUT server at {}:{}: {}",
                        host,
                        port,
                        e
                    );
                    None
                }
                Err(_) => {
                    tracing::error!("Timed out connecting to NUT server at {}:{}", host, port);
                    None
                }
            };

            match conn {
                Some(c) => {
                    tracing::info!("Connected to NUT server at {}:{}", host, port);
                    conn_opt = Some(c);
                    backoff = Duration::from_secs(5);
                }
                None => {
                    emit(&mut old_state, UpsState::default());

                    tokio::select! {
                        _ = tokio::time::sleep(backoff) => {},
                        Ok(()) = config_rx.changed() => {
                            let cfg = config_rx.borrow_and_update();
                            let same_ups = *cfg == (host, port, ups_name_cfg);
                            old_state = after_config_change(old_state.take(), same_ups);
                            host = cfg.0.clone();
                            port = cfg.1;
                            ups_name_cfg = cfg.2.clone();
                            backoff = Duration::from_secs(5);
                        },
                    }
                    backoff = std::cmp::min(backoff * 2, Duration::from_secs(60));
                    continue;
                }
            }
        }

        // Wait for next poll tick or config change
        tokio::select! {
            _ = poll_interval_timer.tick() => {},
            Ok(()) = config_rx.changed() => {
                let cfg = config_rx.borrow_and_update();
                let same_ups = *cfg == (host, port, ups_name_cfg);
                old_state = after_config_change(old_state.take(), same_ups);
                host = cfg.0.clone();
                port = cfg.1;
                ups_name_cfg = cfg.2.clone();
                conn_opt = None;
                backoff = Duration::from_secs(5);
                tracing::info!("Config changed, reconnecting to {}:{}", host, port);
                continue;
            },
        }

        if let Some(mut conn) = conn_opt.take() {
            let ups_list = match tokio::time::timeout(NET_TIMEOUT, conn.list_ups()).await {
                Ok(Ok(list)) => list,
                Ok(Err(e)) => {
                    tracing::error!("Failed to list UPS devices / connection lost: {}", e);
                    emit(&mut old_state, UpsState::default());
                    continue;
                }
                Err(_) => {
                    tracing::error!("Timed out listing UPS devices from {}:{}", host, port);
                    emit(&mut old_state, UpsState::default());
                    continue;
                }
            };

            let available: Vec<String> = ups_list.iter().map(|(name, _)| name.clone()).collect();

            let (ups_name, ups_desc) = match select_ups(&ups_list, &ups_name_cfg) {
                Some(pair) => pair,
                None => {
                    if ups_name_cfg.is_empty() {
                        tracing::warn!("NUT server at {}:{} reports no UPS devices", host, port);
                    } else {
                        tracing::error!(
                            "Configured UPS '{}' not found at {}:{}. Available: [{}]",
                            ups_name_cfg,
                            host,
                            port,
                            available.join(", ")
                        );
                    }
                    emit(&mut old_state, UpsState::default());
                    continue;
                }
            };

            let vars = match tokio::time::timeout(NET_TIMEOUT, conn.list_vars(&ups_name)).await {
                Ok(Ok(vars)) => vars,
                Ok(Err(e)) => {
                    tracing::warn!("Failed to fetch vars for UPS {}: {}", ups_name, e);
                    emit(&mut old_state, UpsState::default());
                    continue;
                }
                Err(_) => {
                    tracing::warn!("Timed out fetching vars for UPS {}", ups_name);
                    emit(&mut old_state, UpsState::default());
                    continue;
                }
            };

            match parse_ups_state(&ups_name, &ups_desc, vars) {
                Some(mut state) => {
                    state.available_ups = available;
                    emit(&mut old_state, state);
                    conn_opt = Some(conn);
                }
                None => {
                    // ups.status was absent: treat the poll as failed rather than emitting a
                    // state with empty flags (which would flap "Power Restored"). Keep the
                    // connection and try again next tick.
                    conn_opt = Some(conn);
                }
            }
        }
    }
}

/// The state the next poll is compared with. Failures before the first
/// successful poll are not recorded: nothing was lost yet, so the first success
/// must not be announced as "Connection Restored".
fn next_baseline(old: Option<UpsState>, mut new: UpsState) -> Option<UpsState> {
    let was_open = old.as_ref().is_some_and(|o| o.outage_open);
    new.outage_open = new.on_battery() || (was_open && !new.on_mains());
    if old.is_none() && !new.connection_ok {
        None
    } else {
        Some(new)
    }
}

/// The baseline after the settings are saved. A different UPS is not compared
/// with the old one's readings, and an outage on the old one is not its own. A
/// lost connection is kept, so that reaching the new one is announced.
fn after_config_change(old: Option<UpsState>, same_ups: bool) -> Option<UpsState> {
    if same_ups {
        return old;
    }
    old.filter(|s| !s.connection_ok).map(|s| UpsState {
        outage_open: false,
        ..s
    })
}

/// Pick which UPS to monitor from a NUT `list_ups` result.
///
/// An empty `configured` name keeps the historical "first UPS" behavior. A
/// non-empty name must match exactly; a missing name yields `None` so the caller
/// can treat it as a connection-level failure rather than silently falling back.
fn select_ups(list: &[(String, String)], configured: &str) -> Option<(String, String)> {
    if configured.is_empty() {
        list.first().cloned()
    } else {
        list.iter().find(|(name, _)| name == configured).cloned()
    }
}

/// Parses a float, rejecting non-finite values. Rust accepts "nan" and "inf",
/// and a NaN here would both render as "NaN W" and block the fallback to a
/// good reading, since it is Some.
fn parse_finite(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn parse_ups_state(name: &str, desc: &str, vars: Vec<rups::Variable>) -> Option<UpsState> {
    let mut state = UpsState {
        name: name.to_string(),
        description: desc.to_string(),
        connection_ok: true,
        last_updated: Instant::now(),
        ..Default::default()
    };

    let mut saw_status = false;
    // Held separately so ups.realpower wins regardless of the order vars arrive in.
    let mut output_realpower: Option<f64> = None;
    for var in vars {
        let var_name = var.name();
        let value = var.value();

        match var_name {
            "ups.status" => {
                state.status = parse_status(&value);
                saw_status = true;
            }
            "battery.charge" => state.battery_charge = var.value().parse().ok(),
            "battery.charge.low" => state.battery_charge_low = var.value().parse().ok(),
            "battery.runtime" => state.battery_runtime_secs = var.value().parse().ok(),
            "battery.voltage" => state.battery_voltage = var.value().parse().ok(),
            "input.voltage" => state.input_voltage = var.value().parse().ok(),
            "output.voltage" => state.output_voltage = var.value().parse().ok(),
            "ups.load" => state.ups_load = var.value().parse().ok(),
            // ups.power is apparent power in VA, not watts, so it is deliberately
            // not read here: reporting it as watts overstates draw by the power
            // factor. Only the realpower variables carry watts.
            "ups.realpower" => state.power_watts = parse_finite(&var.value()),
            "output.realpower" => output_realpower = parse_finite(&var.value()),
            "ups.temperature" => state.temperature = var.value().parse().ok(),
            "ups.mfr" => state.manufacturer = Some(var.value().to_string()),
            "ups.model" => state.model = Some(var.value().to_string()),
            "ups.serial" => state.serial = Some(var.value().to_string()),
            "ups.firmware" => state.firmware_version = Some(var.value().to_string()),
            "input.frequency" => state.frequency = var.value().parse().ok(),
            "ups.efficiency" => state.efficiency = var.value().parse().ok(),
            "driver.name" => {
                if value.contains("usb") {
                    state.connection_type = Some("USB".to_string());
                } else if value.contains("snmp") || value.contains("netxml") {
                    state.connection_type = Some("Network".to_string());
                } else {
                    state.connection_type = Some(value.to_string());
                }
            }
            _ => {}
        }
    }

    if state.power_watts.is_none() {
        state.power_watts = output_realpower;
    }

    if !saw_status {
        tracing::warn!("UPS {} response is missing ups.status; treating poll as failed", name);
        return None;
    }

    Some(state)
}

fn parse_status(status_str: &str) -> UpsStatus {
    let mut flags = Vec::new();
    for part in status_str.split_whitespace() {
        match part {
            "OL" => flags.push(StatusFlag::Online),
            "OB" => flags.push(StatusFlag::OnBattery),
            "LB" => flags.push(StatusFlag::LowBattery),
            "RB" => flags.push(StatusFlag::ReplaceBattery),
            "CHRG" => flags.push(StatusFlag::Charging),
            "DISCHRG" => flags.push(StatusFlag::Discharging),
            "BOOST" => flags.push(StatusFlag::Boost),
            "TRIM" => flags.push(StatusFlag::Trim),
            "FSD" => flags.push(StatusFlag::ForcedShutdown),
            "NOCOMM" => flags.push(StatusFlag::NoCommunication),
            "OVER" => flags.push(StatusFlag::Overloaded),
            "BYPASS" => flags.push(StatusFlag::Bypass),
            "OFF" => flags.push(StatusFlag::Off),
            _ => tracing::warn!("Unknown UPS status flag: {}", part),
        }
    }
    UpsStatus { flags }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rups::Variable;
    use std::sync::{Arc, Mutex};

    /// Notification server that reports each summary it is asked to show.
    struct FakeNotifications(tokio::sync::mpsc::UnboundedSender<String>);

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl FakeNotifications {
        #[allow(clippy::too_many_arguments)]
        fn notify(
            &self,
            _app_name: String,
            _replaces_id: u32,
            _app_icon: String,
            summary: String,
            _body: String,
            _actions: Vec<String>,
            _hints: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
            _expire_timeout: i32,
        ) -> u32 {
            self.0.send(summary).expect("test is listening");
            1
        }

        fn close_notification(&self, _id: u32) {}
    }

    /// A port that refuses connections for as long as the socket is held: it is
    /// bound, so nothing else can take it, but not listening.
    fn refusing_port() -> (tokio::net::TcpSocket, u16) {
        let socket = tokio::net::TcpSocket::new_v4().expect("socket");
        socket.bind("127.0.0.1:0".parse().unwrap()).expect("bind");
        let port = socket.local_addr().expect("addr").port();
        (socket, port)
    }

    type Status = Arc<Mutex<Option<&'static str>>>;

    /// Starts a fake upsd. Its status can be changed; `None` drops clients.
    fn start_nut(status: Option<&'static str>) -> (u16, Status) {
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = server.local_addr().expect("addr").port();
        let status = Arc::new(Mutex::new(status));
        let shared = status.clone();
        std::thread::spawn(move || serve_nut(server, std::sync::mpsc::channel().0, shared));
        (port, status)
    }

    /// The real polling loop, with its notifications captured. Private bus only.
    struct Session {
        config: watch::Sender<(String, u16, String)>,
        state: watch::Receiver<UpsState>,
        shown: tokio::sync::mpsc::UnboundedReceiver<String>,
        _notifications: zbus::Connection,
    }

    impl Session {
        async fn start(port: u16) -> Self {
            let (shown_tx, shown) = tokio::sync::mpsc::unbounded_channel();
            let notifications = zbus::connection::Builder::session()
                .unwrap()
                .serve_at("/org/freedesktop/Notifications", FakeNotifications(shown_tx))
                .unwrap()
                .name("org.freedesktop.Notifications")
                .unwrap()
                .build()
                .await
                .expect("notification server");
            let (state_tx, state) = watch::channel(UpsState::default());
            let (config, config_rx) = watch::channel(("127.0.0.1".into(), port, String::new()));
            tokio::spawn(run_polling_loop(state_tx, config_rx, Duration::from_millis(50)));
            Self {
                config,
                state,
                shown,
                _notifications: notifications,
            }
        }

        fn save(&self, port: u16) {
            let config = ("127.0.0.1".into(), port, String::new());
            self.config.send(config).expect("poller alive");
        }

        async fn polled(&mut self, matches: impl Fn(&UpsState) -> bool) {
            let wait = self.state.wait_for(|s| matches(s));
            let reached = tokio::time::timeout(Duration::from_secs(5), wait).await;
            reached.expect("state reached").expect("poller alive");
        }

        /// Everything announced until nothing new arrives for a few polls.
        async fn announced(&mut self) -> Vec<String> {
            let mut all = Vec::new();
            let quiet = Duration::from_millis(400);
            while let Ok(Some(summary)) = tokio::time::timeout(quiet, self.shown.recv()).await {
                all.push(summary);
            }
            all
        }
    }

    #[test]
    fn saving_settings_while_disconnected_keeps_the_restored_announcement() {
        let name = "poller::tests::saving_settings_while_disconnected_keeps_the_restored_announcement";
        crate::instance::tests::on_private_bus(name, async {
            let (port, status) = start_nut(Some("OL"));
            let mut session = Session::start(port).await;
            session.polled(|s| s.connection_ok).await;
            *status.lock().unwrap() = None;
            assert_eq!(session.announced().await, ["UPS: Connection Lost"]);

            // Saved once while the server is still down, and again once it is up.
            session.save(port);
            assert!(session.announced().await.is_empty());
            *status.lock().unwrap() = Some("OL");
            session.save(port);
            assert_eq!(session.announced().await, ["UPS: Connection Restored"]);
        });
    }

    #[test]
    fn an_outage_is_not_carried_over_to_another_ups() {
        let name = "poller::tests::an_outage_is_not_carried_over_to_another_ups";
        crate::instance::tests::on_private_bus(name, async {
            let (port, status) = start_nut(Some("OB"));
            let (other_port, _other) = start_nut(Some("OL"));
            let mut session = Session::start(port).await;
            assert_eq!(session.announced().await, ["UPS: On Battery"]);
            *status.lock().unwrap() = None;
            assert_eq!(session.announced().await, ["UPS: Connection Lost"]);

            session.save(other_port);
            assert_eq!(session.announced().await, ["UPS: Connection Restored"]);
        });
    }

    #[test]
    fn switching_ups_during_an_outage_is_not_power_restored() {
        let name = "poller::tests::switching_ups_during_an_outage_is_not_power_restored";
        crate::instance::tests::on_private_bus(name, async {
            let (port, _status) = start_nut(Some("OB"));
            let (other_port, _other) = start_nut(Some("OL"));
            let mut session = Session::start(port).await;
            assert_eq!(session.announced().await, ["UPS: On Battery"]);

            session.save(other_port);
            session.polled(|s| s.on_mains()).await;
            assert!(session.announced().await.is_empty());
        });
    }

    #[test]
    fn reaching_a_server_after_wrong_settings_is_announced() {
        let name = "poller::tests::reaching_a_server_after_wrong_settings_is_announced";
        crate::instance::tests::on_private_bus(name, async {
            let (port, status) = start_nut(Some("OL"));
            let (other_port, _other) = start_nut(Some("OL"));
            let (_reserved, refusing_port) = refusing_port();

            let mut session = Session::start(port).await;
            session.polled(|s| s.connection_ok).await;
            *status.lock().unwrap() = None;
            assert_eq!(session.announced().await, ["UPS: Connection Lost"]);

            session.save(refusing_port);
            assert!(session.announced().await.is_empty());
            // A NUL byte is refused before any DNS lookup.
            let invalid = ("\0".to_string(), port, String::new());
            session.config.send(invalid).expect("poller alive");
            assert!(session.announced().await.is_empty());
            session.save(other_port);
            assert_eq!(session.announced().await, ["UPS: Connection Restored"]);
        });
    }

    #[test]
    fn saving_unchanged_settings_keeps_the_outage() {
        let name = "poller::tests::saving_unchanged_settings_keeps_the_outage";
        crate::instance::tests::on_private_bus(name, async {
            let (port, status) = start_nut(Some("OB"));
            let mut session = Session::start(port).await;
            assert_eq!(session.announced().await, ["UPS: On Battery"]);
            *status.lock().unwrap() = Some("WAIT");
            session.polled(|s| s.status.flags.is_empty()).await;

            session.save(port);
            assert!(session.announced().await.is_empty());
            *status.lock().unwrap() = Some("OL");
            assert_eq!(session.announced().await, ["UPS: Power Restored"]);
        });
    }

    #[test]
    fn parse_ups_state_without_status_returns_none() {
        let vars = vec![
            Variable::parse("battery.charge", "80".to_string()),
            Variable::parse("ups.load", "20".to_string()),
        ];
        assert!(parse_ups_state("myups", "desc", vars).is_none());
    }

    #[test]
    fn connecting_for_the_first_time_is_not_a_restored_connection() {
        let up = UpsState {
            connection_ok: true,
            ..Default::default()
        };
        // Server not up yet at login, then it appears.
        let before = next_baseline(None, UpsState::default());
        assert!(notifier::transition_notifications(before.as_ref(), &up).is_empty());

        // A connection that existed and dropped is still announced.
        let lost = next_baseline(Some(up.clone()), UpsState::default());
        let restored = notifier::transition_notifications(lost.as_ref(), &up);
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].summary, "UPS: Connection Restored");
    }

    /// Summaries raised by each step, feeding states through as the loop does.
    fn announce(steps: &[Option<&str>]) -> Vec<Vec<&'static str>> {
        let mut old = None;
        let mut raised = Vec::new();
        for step in steps {
            let new = match step {
                Some(status) => UpsState {
                    connection_ok: true,
                    status: parse_status(status),
                    ..Default::default()
                },
                None => UpsState::default(),
            };
            let shown = notifier::transition_notifications(old.as_ref(), &new);
            raised.push(shown.iter().map(|n| n.summary).collect());
            old = next_baseline(old, new);
        }
        raised
    }

    #[test]
    fn power_restored_is_announced_after_an_unclear_status() {
        for between in ["WAIT", "OFF", "OL NOCOMM"] {
            assert_eq!(
                announce(&[Some("OB"), Some(between), Some(between), Some("OL"), Some("OL")]),
                vec![
                    vec!["UPS: On Battery"],
                    vec![],
                    vec![],
                    vec!["UPS: Power Restored"],
                    vec![],
                ],
                "{between}"
            );
        }
    }

    #[test]
    fn power_restored_is_announced_after_a_dropout() {
        assert_eq!(
            announce(&[Some("OB"), None, None, Some("OL"), Some("OL")]),
            vec![
                vec!["UPS: On Battery"],
                vec!["UPS: Connection Lost"],
                vec![],
                vec!["UPS: Connection Restored", "UPS: Power Restored"],
                vec![],
            ]
        );
    }

    #[test]
    fn parse_status_reads_off() {
        assert_eq!(parse_status("OFF").flags, vec![StatusFlag::Off]);
    }

    #[test]
    fn parse_ups_state_with_status_returns_state() {
        let vars = vec![
            Variable::parse("ups.status", "OB DISCHRG".to_string()),
            Variable::parse("battery.charge", "80".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert!(state.connection_ok);
        assert!(state.status.flags.contains(&StatusFlag::OnBattery));
        assert_eq!(state.battery_charge, Some(80.0));
    }

    #[test]
    fn parse_ups_state_prefers_realpower_over_apparent_power() {
        // ups.power is apparent power in VA, not watts. A UPS reporting both a
        // real and an apparent figure must be read as watts.
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("ups.power", "500".to_string()),
            Variable::parse("output.realpower", "300".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, Some(300.0));
    }

    #[test]
    fn parse_ups_state_prefers_ups_realpower_over_output_realpower() {
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("output.realpower", "300".to_string()),
            Variable::parse("ups.realpower", "290".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, Some(290.0));
    }

    #[test]
    fn parse_ups_state_realpower_precedence_is_order_independent() {
        // output.realpower deliberately precedes ups.realpower to prove that
        // arrival order does not decide which key wins.
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("output.realpower", "300".to_string()),
            Variable::parse("ups.realpower", "290".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, Some(290.0));
    }

    #[test]
    fn parse_ups_state_non_finite_output_realpower_is_absent_not_nan() {
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("output.realpower", "nan".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, None);
    }

    #[test]
    fn parse_ups_state_ignores_non_finite_power() {
        // f64::from_str accepts "nan" and "inf"; neither may pin the field and
        // block the fallback to a good reading.
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("ups.realpower", "nan".to_string()),
            Variable::parse("output.realpower", "209".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, Some(209.0));
    }

    #[test]
    fn parse_ups_state_apparent_power_alone_is_not_reported_as_watts() {
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("ups.power", "500".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, None);
    }

    #[test]
    fn parse_ups_state_falls_back_to_output_realpower() {
        let vars = vec![
            Variable::parse("ups.status", "OL".to_string()),
            Variable::parse("output.realpower", "202".to_string()),
        ];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, Some(202.0));
    }

    #[test]
    fn parse_ups_state_without_power_vars_leaves_power_none() {
        let vars = vec![Variable::parse("ups.status", "OL".to_string())];
        let state = parse_ups_state("myups", "desc", vars).expect("state present");
        assert_eq!(state.power_watts, None);
    }

    fn ups_list() -> Vec<(String, String)> {
        vec![
            ("serverroom".to_string(), "Rack UPS".to_string()),
            ("desk".to_string(), "Desk UPS".to_string()),
        ]
    }

    #[test]
    fn select_ups_empty_config_picks_first() {
        let selected = select_ups(&ups_list(), "");
        assert_eq!(selected, Some(("serverroom".to_string(), "Rack UPS".to_string())));
    }

    #[test]
    fn select_ups_named_picks_exact_match() {
        let selected = select_ups(&ups_list(), "desk");
        assert_eq!(selected, Some(("desk".to_string(), "Desk UPS".to_string())));
    }

    #[test]
    fn select_ups_named_not_found_returns_none() {
        assert!(select_ups(&ups_list(), "missing").is_none());
    }

    /// Minimal upsd with one UPS, "ups". Reports the time of each poll while
    /// anyone listens, and drops its clients while `status` is `None`.
    fn serve_nut(
        listener: std::net::TcpListener,
        polls: std::sync::mpsc::Sender<Instant>,
        status: Status,
    ) {
        use std::io::{BufRead, BufReader, Write};
        for stream in listener.incoming() {
            let mut out = stream.expect("accept");
            let requests = BufReader::new(out.try_clone().expect("clone stream")).lines();
            for request in requests.map_while(Result::ok) {
                let Some(status) = *status.lock().unwrap() else {
                    break;
                };
                let reply = if request.starts_with("LIST UPS") {
                    let _ = polls.send(Instant::now());
                    "BEGIN LIST UPS\nUPS ups \"d\"\nEND LIST UPS\n".to_string()
                } else if request.starts_with("LIST VAR") {
                    format!("BEGIN LIST VAR ups\nVAR ups ups.status \"{status}\"\nEND LIST VAR ups\n")
                } else {
                    "1.3\n".to_string()
                };
                if out.write_all(reply.as_bytes()).is_err() {
                    break;
                }
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn polls_missed_while_disconnected_are_not_replayed() {
        let host = || "127.0.0.1".to_string();

        let (_reserved, closed_port) = refusing_port();
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let server_port = server.local_addr().expect("addr").port();
        let (poll_tx, poll_rx) = std::sync::mpsc::channel();
        let status = Arc::new(Mutex::new(Some("OL")));
        std::thread::spawn(move || serve_nut(server, poll_tx, status));

        let period = Duration::from_millis(100);
        let (state_tx, _state_rx) = watch::channel(UpsState::default());
        let (config_tx, config_rx) = watch::channel((host(), closed_port, String::new()));
        let poller = tokio::spawn(run_polling_loop(state_tx, config_rx, period));

        // Ten periods pass with no server, then the config points at a live one.
        tokio::time::sleep(period * 10).await;
        config_tx.send((host(), server_port, String::new())).expect("poller alive");

        let times: Vec<Instant> = tokio::task::spawn_blocking(move || {
            (0..4)
                .map(|_| poll_rx.recv_timeout(Duration::from_secs(5)).expect("poll"))
                .collect()
        })
        .await
        .expect("collect polls");
        poller.abort();

        let span = times[3] - times[0];
        // Replayed polls arrive within a millisecond of each other.
        assert!(span >= period, "4 polls arrived within {span:?}");
    }
}
