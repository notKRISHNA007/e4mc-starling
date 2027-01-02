//! e4mc for Starling: opening the world to LAN also shares it through an e4mc relay. Open to LAN is
//! seen by the `publish` hook (src/mixins); chat, commands, config and the login check use the mod API.
pub mod access;
pub mod config;
pub mod tunnel;

use access::Access;
use config::Config;
use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, CommandSource, Flow, Hooks, PlayerLoginEvent,
    RegisterCommandsEvent, ServerHost, ServerStoppedEvent, ServerStoppingEvent, ServerTickEvent, Text,
};
use mod_api::text::TextClick;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tunnel::Event;

const ID: &str = "e4mc_starling";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Starting,
    Started,
    Unhealthy,
}

struct Session {
    stop: tokio::sync::watch::Sender<bool>,
    status: Arc<Mutex<Status>>,
}

#[derive(Default)]
struct State {
    dir: PathBuf,
    config: Config,
    /// The LAN port while the world is open.
    port: Option<u16>,
    session: Option<Session>,
    failure: Option<String>,
    events: Vec<Event>,
}

static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(Default::default);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether the world being loaded belongs to an Ely.by account.
static ELY_HOST: AtomicBool = AtomicBool::new(false);

/// From the `ely_host` hook, as the window starts to load a world.
pub fn set_ely_host(ely: bool) {
    ELY_HOST.store(ely, Ordering::Relaxed);
}

/// From the `ely_offline_lan` hook, on the server thread that loads it.
pub fn ely_host() -> bool {
    ELY_HOST.load(Ordering::Relaxed)
}

/// From the `publish` hook: the world is open to LAN on `port`.
pub fn on_published(port: u16) {
    let mut s = state();
    s.port = Some(port);
    if s.config.host_enabled {
        start(&mut s);
    }
}

/// From the `publish` hook, and when the server stops: the world is no longer open, so end the tunnel.
pub fn on_closed() {
    let mut s = state();
    s.port = None;
    stop(&mut s);
    s.events.clear();
}

fn stop(s: &mut State) -> bool {
    s.session.take().map(|session| session.stop.send(true)).is_some()
}

fn status(s: &State) -> Option<Status> {
    s.session.as_ref().map(|x| *x.status.lock().unwrap_or_else(|e| e.into_inner()))
}

fn start(s: &mut State) {
    stop(s);
    let Some(port) = s.port else { return };
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let status = Arc::new(Mutex::new(Status::Starting));
    s.session = Some(Session { stop: stop_tx, status: status.clone() });
    s.failure = None;
    let config = s.config.clone();
    let spawned = std::thread::Builder::new().name("e4mc".into()).spawn(move || {
        let watch = stop_rx.clone();
        let report = |event| {
            let mut s = state();
            if *watch.borrow() {
                return; // a stopped session says nothing
            }
            let new = match &event {
                Event::Domain(d) => {
                    log::info!("e4mc: domain assigned: {d}");
                    Some(Status::Started)
                }
                Event::Failed(e) => {
                    log::error!("e4mc: {e}");
                    s.failure = Some(e.clone());
                    Some(Status::Unhealthy)
                }
                Event::Broadcast(_) => None,
            };
            if let Some(new) = new {
                *status.lock().unwrap_or_else(|e| e.into_inner()) = new;
            }
            s.events.push(event);
        };
        match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => {
                runtime.block_on(tunnel::run(config, tunnel::public_roots(), port, stop_rx, report));
                runtime.shutdown_background();
            }
            Err(e) => report(Event::Failed(e.to_string())),
        }
    });
    if let Err(e) = spawned {
        s.failure = Some(e.to_string());
        s.session = None;
    }
}

fn colored(text: &str, color: &str, click: TextClick) -> Text {
    let mut t = Text::literal(text);
    t.style.color = Some(color.into());
    t.style.click = Some(click);
    t
}

fn render(event: Event, hide: bool) -> Text {
    match event {
        Event::Domain(domain) => {
            let shown = if hide { "hidden, click to copy" } else { &domain };
            Text::literal("Local game hosted on domain [")
                .append(colored(shown, "green", TextClick::CopyToClipboard(domain.clone())))
                .append(Text::literal("]"))
                .append(colored(" (Click here to stop)", "gray", TextClick::RunCommand("/e4mc stop".into())))
        }
        Event::Broadcast(message) => Text::literal(message),
        Event::Failed(e) => Text::literal(format!("An error occurred in e4mc: {e}")),
    }
}

/// Ok(default) when there is no file yet; Err when it exists but cannot be used.
fn load_access() -> Result<Access, String> {
    match std::fs::read(state().dir.join("access.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Access::default()),
        Err(e) => Err(e.to_string()),
    }
}

fn names(list: &std::collections::BTreeSet<String>) -> String {
    if list.is_empty() {
        return "nobody".into();
    }
    list.iter().map(String::as_str).collect::<Vec<_>>().join(", ")
}

fn say(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line.into()), false);
}

fn command(host: &mut dyn ServerHost, words: &[&str], name: Option<&str>) {
    let config = state().config.clone();
    match words {
        ["e4mc", "start"] => {
            let mut s = state();
            let line = match s.port {
                None => "Open the world to LAN first".to_owned(),
                Some(_) if matches!(status(&s), Some(Status::Starting | Status::Started)) => "e4mc is already running".to_owned(),
                Some(port) => {
                    start(&mut s);
                    format!("Starting e4mc for port {port}...")
                }
            };
            drop(s);
            say(host, line);
        }
        ["e4mc", "stop"] => {
            let stopped = stop(&mut state());
            say(host, if stopped { "Local game no longer publicly hosted" } else { "Local game not publicly hosted" });
        }
        ["e4mc", "restart"] => {
            let mut s = state();
            let line = match s.port {
                None => "Local game not publicly hosted",
                Some(_) if status(&s) == Some(Status::Started) => "e4mc is already running",
                Some(_) => {
                    start(&mut s);
                    "Restarting e4mc..."
                }
            };
            drop(s);
            say(host, line);
        }
        // Network checks run off the server thread; the result arrives as a chat message.
        ["e4mc", "doctor"] => {
            say(host, "Generating troubleshooting information. Please stand by.");
            std::thread::spawn(move || {
                let relay = match tunnel::relay(&config) {
                    Ok(r) => format!("relay id is {}, host is {}, port is {}", r.id, r.host, r.port),
                    Err(e) => format!("broker request failed: {e}"),
                };
                let mut s = state();
                let failure = s.failure.clone().unwrap_or_else(|| "none recorded".into());
                let report = format!("e4mc_starling {}\n{relay}\nlast error: {failure}", env!("CARGO_PKG_VERSION"));
                log::info!("e4mc doctor:\n{report}");
                s.events.push(Event::Broadcast(report));
            });
        }
        ["e4mc", "conninfo"] => say(host, "Dialtone is not supported: players connect by LAN or through the relay."),
        _ if !config.restore_dedicated_commands => say(host, "Disabled by restoreDedicatedCommands"),
        ["e4mc", list, rest @ ..] => {
            let mut access = match load_access() {
                Ok(a) => a,
                Err(e) => return say(host, format!("Cannot read access.json, nothing changed: {e}")),
            };
            let name = name.map(str::to_ascii_lowercase);
            let mut kick = None;
            match (*list, rest, name) {
                ("banlist", _, _) => return say(host, format!("Banned: {}", names(&access.banned))),
                ("ban", _, Some(n)) => {
                    access.banned.insert(n.clone());
                    kick = Some(n);
                }
                ("pardon", _, Some(n)) => {
                    access.banned.remove(&n);
                }
                ("whitelist", ["on"], _) => access.whitelist_on = Some(true),
                ("whitelist", ["off"], _) => access.whitelist_on = Some(false),
                ("whitelist", ["add"], Some(n)) => {
                    access.whitelist.insert(n);
                }
                ("whitelist", ["remove"], Some(n)) => {
                    access.whitelist.remove(&n);
                }
                ("whitelist", ["list"], _) => return say(host, format!("Whitelisted: {}", names(&access.whitelist))),
                _ => return,
            }
            let saved = serde_json::to_vec_pretty(&access)
                .map_err(|e| e.to_string())
                .and_then(|b| {
                    // Written aside first: a half-written list would refuse every guest.
                    let path = state().dir.join("access.json");
                    let aside = path.with_extension("tmp");
                    std::fs::write(&aside, b).and_then(|()| std::fs::rename(&aside, &path)).map_err(|e| e.to_string())
                });
            if let Err(e) = saved {
                return say(host, format!("Could not save: {e}"));
            }
            say(host, "Done");
            // Player names are [A-Za-z0-9_]; anything else never reaches a command line.
            if let Some(n) = kick.filter(|n| n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
                host.commands().run_command(&format!("kick {n}"));
            }
        }
        _ => {}
    }
}

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        load_config(host.config_dir().join(ID));
        // Under /e4mc: Sunrise hides the dedicated-only names on integrated servers.
        for usage in [
            "e4mc start", "e4mc start <port:word>", "e4mc stop", "e4mc restart", "e4mc doctor", "e4mc conninfo <player:player>", "e4mc banlist",
            "e4mc ban <name:word>", "e4mc pardon <name:word>", "e4mc whitelist on", "e4mc whitelist off",
            "e4mc whitelist list", "e4mc whitelist add <name:word>", "e4mc whitelist remove <name:word>",
        ] {
            event.commands.push(Command::new(usage).executes(run_command));
        }
    }

    fn player_login(&self, host: &mut dyn ServerHost, event: &mut PlayerLoginEvent<'_>) -> Flow {
        let config = state().config.clone();
        // The game refuses a guest who takes the owner's name while the owner is online, so this
        // name is the owner. Anyone else is a guest, whether by LAN or through the relay.
        let owner = host
            .players()
            .singleplayer_profile()
            .is_some_and(|p| p.name.eq_ignore_ascii_case(event.name));
        if !config.restore_dedicated_commands || owner {
            return Flow::Continue;
        }
        let refusal = match load_access() {
            Ok(access) => access.refusal(event.name, config.use_white_list),
            // Fail closed: a broken list must not let a banned player in.
            Err(e) => {
                log::error!("e4mc: access.json: {e}");
                Some("multiplayer.disconnect.generic")
            }
        };
        match refusal {
            Some(key) => {
                *event.reason = Some(Text::translate(key, Vec::new()));
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut ServerTickEvent<'_>) {
        let (events, hide) = {
            let mut s = state();
            if s.events.is_empty() {
                return;
            }
            (std::mem::take(&mut s.events), s.config.hide_domain_in_chat)
        };
        let owner = host.players().singleplayer_profile().map(|p| p.uuid);
        let Some(player) = owner.and_then(|id| host.player(id)) else {
            // Not in the world yet: keep them, in order, for a later tick.
            state().events.splice(0..0, events);
            return;
        };
        for event in events {
            let _ = player.tell(host, render(event, hide));
        }
    }

    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        on_closed();
    }

    /// `server_stopping` does not fire when a crash ends the world; this always does.
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        on_closed();
    }
}

/// `config/e4mc_starling/e4mc.toml`, written with the defaults on first use.
fn load_config(dir: PathBuf) {
    let path = dir.join("e4mc.toml");
    if !path.exists() {
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, config::DEFAULT)) {
            log::warn!("e4mc: cannot write the default config: {e}");
        }
    }
    let loaded = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| toml::from_str::<Config>(&t).map_err(|e| e.to_string()));
    let mut s = state();
    s.dir = dir;
    match loaded {
        Ok(config) => s.config = config,
        Err(e) => log::warn!("e4mc: bad config, keeping the previous one: {e}"),
    }
}

/// Owner only: the domain opens the world to the internet.
fn run_command(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    invocation: &CommandInvocation,
) -> Result<i32, Box<Text>> {
    let allowed = match source {
        CommandSource::Player { player, .. } => player.is_singleplayer_owner(host),
        _ => false,
    };
    if !allowed {
        return Err(Text::literal("Only the world's owner can use /e4mc").into());
    }
    let words: Vec<&str> = invocation.literals.iter().map(String::as_str).collect();
    let name = invocation.argument("name").and_then(|v| match v {
        CommandArgumentValue::String(w) => Some(w.clone()),
        _ => None,
    });
    command(host, &words, name.as_deref());
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_read_as_names() {
        let mut list = std::collections::BTreeSet::new();
        assert_eq!(names(&list), "nobody");
        list.insert("steve".to_owned());
        list.insert("alex".to_owned());
        assert_eq!(names(&list), "alex, steve");
    }

    #[test]
    fn a_hidden_domain_only_shows_when_copied() {
        let shown = |hide| {
            let line = render(Event::Domain("a.e4mc.link".into()), hide);
            format!("{line:?}").matches("a.e4mc.link").count()
        };
        assert_eq!(shown(true), 1, "only as what the click copies");
        assert_eq!(shown(false), 2);
    }

    #[test]
    fn closing_the_world_ends_the_tunnel_and_forgets_the_port() {
        {
            let mut s = state();
            s.config.host_enabled = false;
        }
        on_published(25565);
        assert_eq!(state().port, Some(25565));
        assert_eq!(status(&state()), None, "hostEnabled = false must not share the world");
        on_closed();
        assert_eq!(state().port, None);
        assert!(state().session.is_none());
    }
}
