//! Tailscale is our address book. Never accept a URL, command or address from the webview.
use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chrono::DateTime;
use reqwest::{redirect, Client, Response};
use serde::Deserialize;
use serde_json::Value;

use super::{Capacity, Device, Sample};

const INVALID: &str = "The server returned an invalid device list.";
const OFFLINE: &str = "Can't reach the Room Left server. Check Tailscale on both devices.";
const DISCONNECTED: &str =
    "Connect Tailscale with your personal account to see your other devices.";
const MAX_FEED: usize = 1024 * 1024;
// Starting the Tailscale app as a CLI can take several seconds on a busy Mac.
pub(super) const DISCOVERY_TIMEOUT: Duration =
    Duration::from_secs(if cfg!(target_os = "macos") { 8 } else { 4 });
pub(super) const REQUEST_TIMEOUT: Duration = Duration::from_secs(6);

#[derive(Debug)]
pub(super) enum NetworkError {
    DiscoveryTimeout,
    Transport,
    Other(&'static str),
}

impl NetworkError {
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::DiscoveryTimeout => "Tailscale took too long to list devices. Try again.",
            Self::Transport => OFFLINE,
            Self::Other(message) => message,
        }
    }
}

impl From<crate::exec::ExecError> for NetworkError {
    fn from(error: crate::exec::ExecError) -> Self {
        match error {
            crate::exec::ExecError::TimedOut => Self::DiscoveryTimeout,
            crate::exec::ExecError::Spawn(_) => Self::Other(DISCONNECTED),
        }
    }
}

impl From<&'static str> for NetworkError {
    fn from(message: &'static str) -> Self {
        Self::Other(message)
    }
}

#[derive(Clone)]
pub(super) struct Network {
    pub me: String,
    pub name: String,
    pub peers: Vec<Device>,
    hubs: Vec<Hub>,
}

#[derive(Clone)]
struct Hub {
    id: String,
    host: String,
    addresses: Vec<SocketAddr>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponseBody {
    version: u8,
    generated_at: i64,
    self_id: String,
    viewer_id: String,
    devices: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    id: String,
    sample: Option<Sample>,
}

fn cli() -> Option<PathBuf> {
    #[cfg(windows)]
    let paths = [PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"Tailscale\tailscale.exe")];
    #[cfg(target_os = "macos")]
    let paths = [
        PathBuf::from("/opt/homebrew/bin/tailscale"),
        PathBuf::from("/usr/local/bin/tailscale"),
        PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"),
    ];
    #[cfg(not(any(windows, target_os = "macos")))]
    let paths = [
        PathBuf::from("/usr/bin/tailscale"),
        PathBuf::from("/usr/local/bin/tailscale"),
    ];
    paths.into_iter().find(|p| p.is_file())
}

pub(super) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub(super) fn label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn dns(node: &Value) -> Option<(&str, &str)> {
    let domain = node.get("DNSName")?.as_str()?.trim_end_matches('.');
    let (name, suffix) = domain.split_once('.')?;
    (label(name) && label(suffix.strip_suffix(".ts.net")?)).then_some((name, suffix))
}

fn tailscale_ip(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => matches!(ip.octets(), [100, 64..=127, _, _]),
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

fn owned(node: &Value, uid: u64) -> bool {
    uid != 0
        && node["UserID"].as_u64() == Some(uid)
        && (node["Tags"].is_null() || node["Tags"].as_array().is_some_and(Vec::is_empty))
        && (node["ShareeNode"].is_null() || node["ShareeNode"] == false)
}

pub(super) fn os_label(os: &str) -> &str {
    match os {
        "windows" | "macOS" | "linux" | "iOS" | "android" => os,
        _ => "other",
    }
}

impl Network {
    pub async fn discover() -> Result<Self, NetworkError> {
        let cli = cli().ok_or("Install Tailscale to see your other devices.")?;
        let result = crate::exec::run(
            &cli,
            &["status", "--json"],
            cli.parent().ok_or(DISCONNECTED)?,
            DISCOVERY_TIMEOUT,
        )
        .await?;
        let status: Value = serde_json::from_str(&result.stdout).map_err(|_| DISCONNECTED)?;
        Self::parse(&status).ok_or(NetworkError::Other(DISCONNECTED))
    }

    fn parse(status: &Value) -> Option<Self> {
        let me = &status["Self"];
        let uid = me["UserID"].as_u64()?;
        let my_id = me["ID"].as_str()?;
        let (name, suffix) = dns(me)?;
        if status["BackendState"] != "Running"
            || me["Online"] != true
            || !owned(me, uid)
            || !valid_id(my_id)
        {
            return None;
        }
        let mut peers = Vec::new();
        let mut hubs = Vec::new();
        let mut ids = HashSet::from([my_id]);
        for node in status["Peer"]
            .as_object()
            .into_iter()
            .flat_map(|nodes| nodes.values())
        {
            let Some((name, peer_suffix)) = dns(node) else {
                continue;
            };
            let Some(id) = node["ID"].as_str() else {
                continue;
            };
            if peer_suffix != suffix || !owned(node, uid) || !valid_id(id) || !ids.insert(id) {
                continue;
            }
            let os = os_label(node["OS"].as_str().unwrap_or_default());
            let online = node["Online"] == true;
            let last_seen = node["LastSeen"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.timestamp_millis())
                .filter(|t| *t > 0 && !online);
            let addresses: Vec<_> = node["TailscaleIPs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s.as_str()?.parse().ok())
                .filter(tailscale_ip)
                .map(|ip| SocketAddr::new(ip, 8443))
                .collect();
            let can_host = os == "linux" && !addresses.is_empty();
            if can_host && online {
                hubs.push(Hub {
                    id: id.into(),
                    host: format!("{name}.{suffix}"),
                    addresses,
                });
            }
            peers.push(Device {
                id: id.into(),
                name: name.into(),
                os: os.into(),
                online,
                last_seen,
                can_host,
                sample: None,
            });
        }
        peers.sort_by(|a, b| a.name.cmp(&b.name));
        Some(Self {
            me: my_id.into(),
            name: name.into(),
            peers,
            hubs,
        })
    }

    pub fn address(&self, id: &str) -> Option<String> {
        self.hubs
            .iter()
            .find(|h| h.id == id)
            .map(|h| format!("{}:8443", h.host))
    }

    fn client(&self, id: &str) -> Result<(Client, String), &'static str> {
        let hub = self
            .hubs
            .iter()
            .find(|h| h.id == id)
            .ok_or("The selected server is offline or no longer on this account.")?;
        // HTTPS still verifies the machine's MagicDNS certificate. Pin the
        // transport to the addresses tailscaled assigned to this exact node.
        let client = Client::builder()
            .https_only(true)
            .no_proxy()
            .resolve_to_addrs(&hub.host, &hub.addresses)
            .redirect(redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3))
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|_| OFFLINE)?;
        Ok((client, format!("https://{}:8443/v1/capacity", hub.host)))
    }

    pub async fn fetch(&mut self, id: &str) -> Result<(), &'static str> {
        let (client, url) = self.client(id)?;
        let mut response = client
            .get(url)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|_| OFFLINE)?;
        check_status(&response, 200)?;
        let mime = response
            .headers()
            .get("content-type")
            .and_then(|s| s.to_str().ok())
            .and_then(|s| s.split(';').next());
        if mime != Some("application/json")
            || response
                .content_length()
                .is_some_and(|n| n > MAX_FEED as u64)
        {
            return Err(INVALID);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
            if bytes.len() + chunk.len() > MAX_FEED {
                return Err(INVALID);
            }
            bytes.extend_from_slice(&chunk);
        }
        self.apply(id, &bytes, chrono::Utc::now().timestamp_millis())
    }

    fn apply(&mut self, id: &str, bytes: &[u8], now: i64) -> Result<(), &'static str> {
        let body: ResponseBody = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
        let mut seen = HashSet::new();
        if body.version != 1
            || body.self_id != id
            || body.viewer_id != self.me
            || body.generated_at <= 0
            || body.devices.len() > 128
            || body
                .devices
                .iter()
                .any(|r| !valid_id(&r.id) || !seen.insert(r.id.as_str()))
            || !seen.contains(id)
            || !seen.contains(self.me.as_str())
        {
            return Err(INVALID);
        }
        // The local daemon decides membership, OS, name and online state.
        // Only merge counters for stable IDs present in both inventories.
        for row in body.devices {
            let Some(device) = self.peers.iter_mut().find(|p| p.id == row.id) else {
                continue;
            };
            let Some(mut sample) = row.sample else {
                continue;
            };
            if !sample.capacity.valid() || !(1..=body.generated_at).contains(&sample.at) {
                continue;
            }
            let age = body.generated_at - sample.at;
            if age >= 86_400_000 {
                continue;
            }
            // Preserve elapsed age even if the remote clock differs from ours.
            sample.server_at = Some(sample.at);
            sample.at = now - age;
            device.sample = Some(sample);
        }
        Ok(())
    }

    pub async fn publish(&self, id: &str, sample: Capacity) -> Result<(), NetworkError> {
        let (client, url) = self.client(id)?;
        let mut body = serde_json::to_value(sample).map_err(|_| INVALID)?;
        body["version"] = 1.into();
        // A server before 0.3.4 refuses a report with a CPU figure. Send that
        // server memory and disks alone, and ask again later in case it was upgraded.
        static REFUSED: Mutex<Option<(String, Instant)>> = Mutex::new(None);
        let known = REFUSED.lock().ok().and_then(|r| r.clone());
        if known.is_some_and(|(server, at)| server == id && at.elapsed() < Duration::from_secs(600)) {
            without_cpu(&mut body);
        }
        loop {
            let response = client
                .put(&url)
                .header("Content-Type", "application/json")
                .body(body.to_string())
                .send()
                .await
                .map_err(|_| NetworkError::Transport)?;
            if response.status().as_u16() == 400 && without_cpu(&mut body) {
                if let Ok(mut refused) = REFUSED.lock() {
                    *refused = Some((id.to_owned(), Instant::now()));
                }
                continue;
            }
            return check_status(&response, 204).map_err(NetworkError::Other);
        }
    }
}

fn without_cpu(body: &mut serde_json::Value) -> bool {
    body.as_object_mut().is_some_and(|fields| fields.remove("cpu").is_some())
}

fn check_status(response: &Response, expected: u16) -> Result<(), &'static str> {
    match response.status().as_u16() {
        code if code == expected => Ok(()),
        403 => Err("Access denied. Use untagged devices signed in to the same Tailscale account."),
        404 | 501 => {
            Err("Upgrade the Room Left service on this Linux device to enable capacity readings.")
        }
        _ => Err(OFFLINE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn status() -> Value {
        let me = json!({"ID":"me","Online":true,"UserID":7,"DNSName":"laptop.home.ts.net."});
        let hub = json!({"ID":"host","OS":"linux","Online":true,"UserID":7,
            "DNSName":"box.home.ts.net.","TailscaleIPs":["100.64.0.1","fd7a:115c:a1e0::1"]});
        let phone = json!({"ID":"phone","OS":"android","Online":false,"UserID":7,
            "DNSName":"phone.home.ts.net.","LastSeen":"2026-12-26T00:00:00Z"});
        json!({"BackendState":"Running","Self":me,"Peer":{"a":hub,"b":phone}})
    }

    fn feed() -> Value {
        json!({"version":1,"generatedAt":90_000,"selfId":"host","viewerId":"me",
            "devices":[{"id":"me"},{"id":"phone","online":true,"name":"fake"},
            {"id":"host","sample":{"at":80_000,"memory":{"total":40,"available":10},
                "disks":[{"name":"/","format":"btrfs","total":20,"available":0,"free":2,"removable":false}]}},
            {"id":"not-in-local-inventory"}]})
    }

    #[test]
    fn discovery_requires_same_owner_and_tailnet_and_omits_raw_data() {
        let mut status = status();
        for (i, (key, value)) in [
            ("Tags", json!(["tag:shared"])),
            ("UserID", json!(6)),
            ("ShareeNode", json!(true)),
            ("DNSName", json!("other.wrong.ts.net.")),
            ("DNSName", json!("bad/site.home.ts.net.")),
        ]
        .into_iter()
        .enumerate()
        {
            let mut peer = status["Peer"]["a"].clone();
            peer["ID"] = json!(format!("untrusted{i}"));
            peer[key] = value;
            status["Peer"][format!("other{i}")] = peer;
        }
        let net = Network::parse(&status).unwrap();
        assert_eq!(net.name, "laptop");
        assert_eq!(net.peers.len(), 2);
        assert_eq!(net.hubs.len(), 1);
        assert_eq!(net.hubs[0].addresses.len(), 2);
        assert_eq!(net.address("host").as_deref(), Some("box.home.ts.net:8443"));
        assert!(net.client("https://example.com").is_err());
        assert!(!net.peers[1].online && net.peers[1].last_seen.is_some());
        assert!(!serde_json::to_string(&net.peers)
            .unwrap()
            .contains("home.ts.net"));
        status["Self"]["Tags"] = json!(["tag:host"]);
        assert!(Network::parse(&status).is_none());
    }

    #[test]
    fn never_connect_to_a_non_tailnet_address_or_an_offline_peer() {
        let mut input = status();
        input["Peer"]["a"]["TailscaleIPs"] = json!([
            "127.0.0.1",
            "10.0.0.1",
            "::1",
            "fd7a:115c:a1e1::1",
            "100.63.255.255",
            "100.128.0.1",
            "example.com"
        ]);
        let net = Network::parse(&input).unwrap();
        assert!(net.hubs.is_empty());
        assert!(!net.peers[0].can_host);
        input["Peer"]["a"]["TailscaleIPs"] = json!(["100.100.0.3"]);
        input["Peer"]["a"]["Online"] = json!(false);
        assert!(Network::parse(&input).unwrap().hubs.is_empty());
    }

    #[test]
    fn merge_uses_local_identity_and_rebases_server_age() {
        let mut net = Network::parse(&status()).unwrap();
        net.apply("host", &serde_json::to_vec(&feed()).unwrap(), 123_000)
            .unwrap();
        assert_eq!(net.peers.len(), 2);
        assert_eq!(net.peers[1].name, "phone");
        assert!(!net.peers[1].online);
        let sample = net.peers[0].sample.as_ref().unwrap();
        assert_eq!(sample.at, 113_000);
        assert_eq!(sample.server_at, Some(80_000));
        assert_eq!(sample.capacity.disks[0].space.available, 0);
        assert_eq!(sample.capacity.cpu, None, "a reporter from before CPU sharing is still read");
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn removing_the_server_card_keeps_the_route_and_only_merges_selected_peers() {
        let net = Network::parse(&status()).unwrap();
        let mut view = net.clone();
        let list: crate::devices::list::DeviceList = serde_json::from_value(json!({
            "localName":"", "peers":[{"id":"phone","name":"phone","os":"android","alias":"Work"}]
        }))
        .unwrap();
        list.retain_selected(&mut view.peers);
        assert_eq!(
            view.address("host").as_deref(),
            Some("box.home.ts.net:8443")
        );
        let mut body = feed();
        body["devices"][1]["sample"] = body["devices"][2]["sample"].clone();
        view.apply("host", &serde_json::to_vec(&body).unwrap(), 123_000)
            .unwrap();
        assert_eq!(view.peers.len(), 1);
        assert_eq!(view.peers[0].id, "phone");
        assert!(view.peers[0].sample.is_some());
        assert_eq!(net.peers.len(), 2);
        assert!(net.peers.iter().all(|p| p.sample.is_none()));
    }

    #[test]
    fn reject_identity_mismatch_duplicates_and_impossible_counters() {
        for (key, value) in [
            ("selfId", json!("phone")),
            ("viewerId", json!("another")),
            ("version", json!(3)),
            ("devices", json!([{"id":"host"},{"id":"me"},{"id":"me"}])),
        ] {
            let mut body = feed();
            body[key] = value;
            let mut net = Network::parse(&status()).unwrap();
            assert!(net
                .apply("host", &serde_json::to_vec(&body).unwrap(), 123_000)
                .is_err());
        }
        for (path, value) in [
            ("/memory/available", json!(41)),
            ("/at", json!(91_000)),
            ("/disks/0/free", json!(21)),
            ("/disks/0/name", json!("<img>")),
            ("/disks/0/total", json!(0)),
        ] {
            let mut body = feed();
            *body["devices"][2]["sample"].pointer_mut(path).unwrap() = value;
            let mut net = Network::parse(&status()).unwrap();
            net.apply("host", &serde_json::to_vec(&body).unwrap(), 123_000)
                .unwrap();
            assert!(net.peers[0].sample.is_none());
        }
    }

    #[tokio::test]
    #[ignore = "requires a local Tailscale session; never contacts peers"]
    async fn read_local_roster() {
        let net = Network::discover().await.unwrap();
        println!(
            "{} peers, {} online Linux candidates",
            net.peers.len(),
            net.hubs.len()
        );
    }
}
