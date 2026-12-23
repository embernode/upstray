use std::time::Instant;

#[derive(Debug, Clone)]
pub struct UpsState {
    pub name: String,
    pub description: String,

    // Status
    pub status: UpsStatus,

    // Battery
    pub battery_charge: Option<f64>,
    pub battery_charge_low: Option<f64>,
    pub battery_runtime_secs: Option<u64>,
    pub battery_voltage: Option<f64>,

    // Power
    pub input_voltage: Option<f64>,
    pub output_voltage: Option<f64>,
    pub ups_load: Option<f64>,
    pub power_watts: Option<f64>,

    // Device Info
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub temperature: Option<f64>,
    pub firmware_version: Option<String>,
    pub connection_type: Option<String>,
    pub frequency: Option<f64>,
    pub efficiency: Option<f64>,

    // Meta
    pub last_updated: Instant,
    pub connection_ok: bool,
    // An outage was seen and mains has not been confirmed since. Carried from
    // poll to poll, because the status can go unclear or missing in between.
    pub outage_open: bool,

    // Names of every UPS the last successful list_ups reported (empty when unknown).
    pub available_ups: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpsStatus {
    pub flags: Vec<StatusFlag>,
}

impl std::fmt::Display for UpsStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.flags.is_empty() {
            return write!(f, "Unknown");
        }
        let mut parts = Vec::new();
        for flag in &self.flags {
            parts.push(match flag {
                StatusFlag::Online => "Online",
                StatusFlag::OnBattery => "On Battery",
                StatusFlag::LowBattery => "Low Battery",
                StatusFlag::ReplaceBattery => "Replace Battery",
                StatusFlag::Charging => "Charging",
                StatusFlag::Discharging => "Discharging",
                StatusFlag::Boost => "Boost",
                StatusFlag::Trim => "Trim",
                StatusFlag::ForcedShutdown => "Forced Shutdown",
                StatusFlag::NoCommunication => "No Comm",
                StatusFlag::Overloaded => "Overloaded",
                StatusFlag::Bypass => "Bypass",
                StatusFlag::Off => "Off",
            });
        }
        write!(f, "{}", parts.join(", "))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusFlag {
    Online,          // OL
    OnBattery,       // OB
    LowBattery,      // LB
    ReplaceBattery,  // RB
    Charging,        // CHRG
    Discharging,     // DISCHRG
    Boost,           // BOOST
    Trim,            // TRIM
    ForcedShutdown,  // FSD
    NoCommunication, // NOCOMM
    Overloaded,      // OVER
    Bypass,          // BYPASS
    Off,             // OFF
}

/// The one condition the UI presents, chosen from the full set of status flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Disconnected,
    ShuttingDown,
    LowBattery,
    OnBattery,
    Off,
    Bypass,
    /// Battery below its threshold while mains carries the load.
    LowOnMains,
    Online,
    /// Connected, but the flags do not say where power is coming from.
    Unknown,
}

impl PowerState {
    /// Key main.qml switches on.
    pub fn as_str(self) -> &'static str {
        match self {
            PowerState::Disconnected => "disconnected",
            PowerState::ShuttingDown => "shuttingDown",
            PowerState::LowBattery => "lowBattery",
            PowerState::OnBattery => "onBattery",
            PowerState::Off => "off",
            PowerState::Bypass => "bypass",
            PowerState::LowOnMains => "lowOnMains",
            PowerState::Online => "online",
            PowerState::Unknown => "unknown",
        }
    }
}

impl UpsState {
    fn has(&self, flag: StatusFlag) -> bool {
        self.status.flags.contains(&flag)
    }

    pub fn on_battery(&self) -> bool {
        self.connection_ok && self.has(StatusFlag::OnBattery)
    }

    /// True only when the UPS says so. Not the inverse of `on_battery`: a
    /// status such as "OFF" or "WAIT" claims neither, and "NOCOMM" is stale.
    pub fn on_mains(&self) -> bool {
        self.connection_ok
            && self.has(StatusFlag::Online)
            && !self.has(StatusFlag::OnBattery)
            && !self.has(StatusFlag::NoCommunication)
    }

    /// Checked most urgent first, since several flags are usually set at once.
    pub fn power_state(&self) -> PowerState {
        if !self.connection_ok {
            PowerState::Disconnected
        } else if self.has(StatusFlag::ForcedShutdown) {
            PowerState::ShuttingDown
        } else if self.has(StatusFlag::OnBattery) {
            if self.has(StatusFlag::LowBattery) {
                PowerState::LowBattery
            } else {
                PowerState::OnBattery
            }
        } else if self.has(StatusFlag::NoCommunication) {
            PowerState::Unknown
        } else if self.has(StatusFlag::Off) {
            PowerState::Off
        } else if self.has(StatusFlag::Bypass) {
            PowerState::Bypass
        } else if self.has(StatusFlag::LowBattery) {
            if self.on_mains() {
                PowerState::LowOnMains
            } else {
                PowerState::LowBattery
            }
        } else if self.has(StatusFlag::Online) {
            PowerState::Online
        } else {
            PowerState::Unknown
        }
    }

    /// "good", "warning" or "critical"; empty when there is nothing to judge by.
    pub fn health(&self) -> &'static str {
        if !self.connection_ok {
            return "";
        }
        if self.has(StatusFlag::ReplaceBattery) || self.has(StatusFlag::ForcedShutdown) {
            return "critical";
        }
        if self.has(StatusFlag::Overloaded) {
            return "warning";
        }
        match self.power_state() {
            PowerState::Online => "good",
            PowerState::Unknown => "",
            _ => "warning",
        }
    }
}

impl PartialEq for UpsState {
    fn eq(&self, other: &Self) -> bool {
        // Intentionally excludes last_updated — two states with identical UPS data
        // should compare equal regardless of when they were sampled.
        self.name == other.name
            && self.description == other.description
            && self.status == other.status
            && self.battery_charge == other.battery_charge
            && self.battery_charge_low == other.battery_charge_low
            && self.battery_runtime_secs == other.battery_runtime_secs
            && self.battery_voltage == other.battery_voltage
            && self.input_voltage == other.input_voltage
            && self.output_voltage == other.output_voltage
            && self.ups_load == other.ups_load
            && self.power_watts == other.power_watts
            && self.manufacturer == other.manufacturer
            && self.model == other.model
            && self.serial == other.serial
            && self.temperature == other.temperature
            && self.firmware_version == other.firmware_version
            && self.connection_type == other.connection_type
            && self.frequency == other.frequency
            && self.efficiency == other.efficiency
            && self.connection_ok == other.connection_ok
            && self.outage_open == other.outage_open
            && self.available_ups == other.available_ups
    }
}

impl Default for UpsState {
    fn default() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            status: UpsStatus { flags: vec![] },
            battery_charge: None,
            battery_charge_low: None,
            battery_runtime_secs: None,
            battery_voltage: None,
            input_voltage: None,
            output_voltage: None,
            ups_load: None,
            power_watts: None,
            manufacturer: None,
            model: None,
            serial: None,
            temperature: None,
            firmware_version: None,
            connection_type: None,
            frequency: None,
            efficiency: None,
            last_updated: Instant::now(),
            connection_ok: false,
            outage_open: false,
            available_ups: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StatusFlag::*;

    fn connected(flags: &[StatusFlag]) -> UpsState {
        UpsState {
            name: "myups".to_string(),
            status: UpsStatus {
                flags: flags.to_vec(),
            },
            connection_ok: true,
            ..Default::default()
        }
    }

    #[test]
    fn power_state_and_health_by_status() {
        let cases: &[(&[StatusFlag], PowerState, &str)] = &[
            (&[Online], PowerState::Online, "good"),
            (&[Online, Charging], PowerState::Online, "good"),
            (&[Online, Charging, LowBattery], PowerState::LowOnMains, "warning"),
            (&[Online, ReplaceBattery], PowerState::Online, "critical"),
            (&[Online, Overloaded], PowerState::Online, "warning"),
            (&[Online, Bypass], PowerState::Bypass, "warning"),
            (&[Online, Off], PowerState::Off, "warning"),
            (&[Online, ForcedShutdown], PowerState::ShuttingDown, "critical"),
            (&[Online, NoCommunication], PowerState::Unknown, ""),
            (&[Off], PowerState::Off, "warning"),
            (&[Bypass], PowerState::Bypass, "warning"),
            (&[Off, LowBattery], PowerState::Off, "warning"),
            (&[Bypass, LowBattery], PowerState::Bypass, "warning"),
            (&[], PowerState::Unknown, ""),
            (&[OnBattery, Discharging], PowerState::OnBattery, "warning"),
            (&[OnBattery, LowBattery], PowerState::LowBattery, "warning"),
            (&[LowBattery], PowerState::LowBattery, "warning"),
            (&[OnBattery, ReplaceBattery], PowerState::OnBattery, "critical"),
            (
                &[ForcedShutdown, OnBattery, LowBattery],
                PowerState::ShuttingDown,
                "critical",
            ),
        ];
        for (flags, power, health) in cases {
            let state = connected(flags);
            assert_eq!(state.power_state(), *power, "{flags:?}");
            assert_eq!(state.health(), *health, "{flags:?}");
        }
    }

    #[test]
    fn a_lost_connection_has_no_health_verdict() {
        let state = UpsState::default();
        assert_eq!(state.power_state(), PowerState::Disconnected);
        assert_eq!(state.health(), "");
    }
}
