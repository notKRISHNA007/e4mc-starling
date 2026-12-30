//! Same keys and defaults as e4mc 6.2.3 (`Config.java`). Dialtone keys are read but unused.
use serde::Deserialize;

pub const DEFAULT: &str = r#"# Whether to hide the domain in chat and only allow copying
hideDomainInChat = false
# Use the broker to pick a relay by location, or the fixed relayHost/relayPort
useBroker = true
brokerUrl = "https://broker.e4mc.link/getBestRelay"
relayHost = "test.e4mc.link"
relayPort = 25575
# Enables /e4mc ban, pardon, banlist and whitelist
restoreDedicatedCommands = true
useWhiteList = false
# Whether opening to LAN also shares the world through e4mc
hostEnabled = true
"#;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub hide_domain_in_chat: bool,
    pub use_broker: bool,
    pub broker_url: String,
    pub relay_host: String,
    pub relay_port: u16,
    pub restore_dedicated_commands: bool,
    pub use_white_list: bool,
    pub host_enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hide_domain_in_chat: false,
            use_broker: true,
            broker_url: "https://broker.e4mc.link/getBestRelay".into(),
            relay_host: "test.e4mc.link".into(),
            relay_port: 25575,
            restore_dedicated_commands: true,
            use_white_list: false,
            host_enabled: true,
        }
    }
}
