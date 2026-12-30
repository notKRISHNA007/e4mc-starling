//! The host side of the quiclime protocol. No game types here, so it is testable alone.
//!
//! ALPN `quiclime`. The host opens one bidirectional control stream. Host to relay frames are
//! VarInt length + JSON; relay to host frames are ONE length byte + JSON. The relay then opens
//! one bidirectional stream per joining player, carrying plain Minecraft bytes.
use crate::config::Config;
use serde::Deserialize;
use std::{
    error::Error, future::poll_fn, net::Ipv4Addr, pin::pin, sync::Arc, sync::OnceLock, task::Poll, time::Duration,
};
use tokio::{net::TcpStream, sync::watch, task::JoinSet};

pub type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Reply {
    HasCapabilities { caps: Vec<String> },
    DomainAssignmentComplete { domain: String },
    RequestMessageBroadcast { message: String },
    TicketRegistered,
    #[serde(other)]
    Unknown,
}

#[derive(Debug)]
pub enum Event {
    Domain(String),
    Broadcast(String),
    Failed(String),
}

#[derive(Deserialize)]
pub struct Relay {
    pub id: String,
    pub host: String,
    pub port: u16,
}

pub fn frame(kind: &str) -> Vec<u8> {
    let json = format!(r#"{{"kind":"{kind}"}}"#);
    let mut out = Vec::new();
    let mut len = json.len() as u32;
    while len >= 0x80 {
        out.push(len as u8 | 0x80);
        len >>= 7;
    }
    out.push(len as u8);
    out.extend_from_slice(json.as_bytes());
    out
}

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

pub fn relay(config: &Config) -> Result<Relay> {
    if !config.use_broker {
        return Ok(Relay { id: "custom".into(), host: config.relay_host.clone(), port: config.relay_port });
    }
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();
    let body = agent.get(&config.broker_url).set("Accept", "application/json").call()?.into_string()?;
    Ok(serde_json::from_str(&body)?)
}

pub fn public_roots() -> rustls::RootCertStore {
    rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() }
}

/// Runs until `stop` changes (or its sender drops), or the relay connection ends.
pub async fn run(
    config: Config,
    roots: rustls::RootCertStore,
    local_port: u16,
    mut stop: watch::Receiver<bool>,
    events: impl Fn(Event),
) {
    let link = OnceLock::new();
    // No tokio macros: Starling's offline build does not have `tokio-macros`.
    let result = first(
        async {
            let _ = stop.changed().await;
            Ok(())
        },
        serve(config, roots, local_port, &events, &link),
    )
    .await;
    if let Err(e) = result {
        // Streams only say "connection lost"; the connection knows why (timed out, or the relay's reason).
        let why = link.get().and_then(|(_, connection)| connection.close_reason());
        events(Event::Failed(why.map_or_else(|| e.to_string(), |why| why.to_string())));
    }
    if let Some((endpoint, connection)) = link.get() {
        // The goodbye must leave before the caller drops the runtime. Without it the relay keeps the
        // domain, and its guests hang, until its idle timeout.
        connection.close(0u32.into(), b"");
        let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.wait_idle()).await;
    }
}

type Link = (quinn::Endpoint, quinn::Connection);

/// Tries every address of the relay, as the first may lead nowhere (IPv6 on many phones). Each next
/// one starts a second later without giving up on those before it; the first to answer is used.
async fn connect(relay: &Relay, client: quinn::ClientConfig) -> Result<Link> {
    let mut attempts = JoinSet::new();
    for (i, address) in tokio::net::lookup_host((relay.host.as_str(), relay.port)).await?.enumerate() {
        let (client, host) = (client.clone(), relay.host.clone());
        attempts.spawn(async move {
            tokio::time::sleep(Duration::from_secs(i as u64)).await;
            let bind: std::net::SocketAddr = if address.is_ipv4() { "0.0.0.0:0".parse()? } else { "[::]:0".parse()? };
            let endpoint = quinn::Endpoint::client(bind)?;
            let connection = endpoint.connect_with(client, address, &host)?.await?;
            Result::Ok((endpoint, connection))
        });
    }
    let mut error = "relay has no address".into();
    while let Some(attempt) = attempts.join_next().await {
        match attempt? {
            Ok(link) => return Ok(link),
            Err(e) => error = e,
        }
    }
    Err(error)
}

async fn serve(
    config: Config,
    roots: rustls::RootCertStore,
    local_port: u16,
    events: &impl Fn(Event),
    link: &OnceLock<Link>,
) -> Result<()> {
    // A wrong port would still get a domain, and every guest would then fail to connect.
    if TcpStream::connect((Ipv4Addr::LOCALHOST, local_port)).await.is_err() {
        return Err(format!("nothing is listening on port {local_port}; use the port shown after Open to LAN").into());
    }
    let relay = tokio::task::spawn_blocking(move || relay(&config)).await??;
    log::info!("e4mc: using relay {}", relay.id);
    let provider = provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"quiclime".to_vec()];
    let mut client = quinn::ClientConfig::new(Arc::new(quinn::crypto::rustls::QuicClientConfig::try_from(tls)?));
    let mut transport = quinn::TransportConfig::default();
    transport
        .max_concurrent_bidi_streams(512u32.into())
        // Longer than the original's 10 s: a phone changing between Wi-Fi and mobile data can be offline that long.
        .max_idle_timeout(Some(Duration::from_secs(30).try_into()?))
        .keep_alive_interval(Some(Duration::from_secs(4)))
        .stream_receive_window(1_250_000u32.into());
    client.transport_config(Arc::new(transport));

    // The idle timeout is also how long a silent relay is waited for, which is too long at the start.
    let connected = tokio::time::timeout(Duration::from_secs(15), connect(&relay, client))
        .await
        .map_err(|_| format!("relay {} did not answer", relay.host))??;
    let (_, connection) = link.get_or_init(|| connected);
    let (mut send, mut recv) = connection.open_bi().await?;
    send.write_all(&frame("probe_capabilities")).await?;
    send.write_all(&frame("request_domain_assignment")).await?;

    let control = async {
        loop {
            let mut len = [0u8];
            recv.read_exact(&mut len).await?;
            let mut json = vec![0; len[0] as usize];
            recv.read_exact(&mut json).await?;
            match serde_json::from_slice(&json) {
                Ok(Reply::DomainAssignmentComplete { domain }) => events(Event::Domain(domain)),
                Ok(Reply::RequestMessageBroadcast { message }) => events(Event::Broadcast(message)),
                Ok(_) => {}
                Err(e) => log::warn!("e4mc: unreadable relay message: {e}"),
            }
        }
        #[allow(unreachable_code)]
        Result::Ok(())
    };
    // Dropping the set (on stop or error) aborts every player's bridge.
    let players = async {
        let mut bridges = JoinSet::new();
        loop {
            let (send, recv) = connection.accept_bi().await?;
            while bridges.try_join_next().is_some() {}
            bridges.spawn(async move {
                let mut remote = tokio::io::join(recv, send);
                match TcpStream::connect((Ipv4Addr::LOCALHOST, local_port)).await {
                    Ok(mut local) => {
                        let _ = local.set_nodelay(true);
                        let _ = tokio::io::copy_bidirectional(&mut local, &mut remote).await;
                    }
                    Err(e) => log::warn!("e4mc: cannot reach the local server: {e}"),
                }
            });
        }
        #[allow(unreachable_code)]
        Result::Ok(())
    };
    first(control, players).await
}

/// The output of whichever future finishes first; the other is dropped.
async fn first<T>(a: impl Future<Output = T>, b: impl Future<Output = T>) -> T {
    let (mut a, mut b) = (pin!(a), pin!(b));
    poll_fn(|cx| match a.as_mut().poll(cx) {
        Poll::Ready(out) => Poll::Ready(out),
        Poll::Pending => b.as_mut().poll(cx),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_replies_match_quiclime() {
        let f = frame("probe_capabilities");
        assert_eq!(f[0] as usize, f.len() - 1);
        let r: Reply = serde_json::from_str(r#"{"kind":"domain_assignment_complete","domain":"a.e4mc.link"}"#).unwrap();
        assert_eq!(r, Reply::DomainAssignmentComplete { domain: "a.e4mc.link".into() });
        assert_eq!(serde_json::from_str::<Reply>(r#"{"kind":"new_thing"}"#).unwrap(), Reply::Unknown);
    }
}
