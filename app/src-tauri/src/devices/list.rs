//! Local display preferences. Tailscale alone determines which nodes are
//! eligible, and the selected server alone determines where capacity goes.
use super::{tailnet, Device, Engine, Monitor, NetworkError};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use tauri::State;

const LOCAL: &str = "this-computer";
const MAX_PEERS: usize = 64;
const ICONS: &[&str] = &[
    "laptop", "desktop", "tower", "mini", "server", "drive", "cloud", "phone", "tablet",
    "terminal", "chip", "gamepad", "home", "work",
];
const COLORS: &[&str] = &["blue", "violet", "rose", "orange", "green", "graphite"];

// Ignore a missing, damaged or newer cosmetic choice independently of the roster.
fn read_choice<'de, D: serde::Deserializer<'de>>(
    source: D,
    options: &[&str],
) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(source)? {
        serde_json::Value::String(s) if options.contains(&s.as_str()) => s,
        _ => String::new(),
    })
}

fn read_icon<'de, D: serde::Deserializer<'de>>(source: D) -> Result<String, D::Error> {
    read_choice(source, ICONS)
}

fn read_color<'de, D: serde::Deserializer<'de>>(source: D) -> Result<String, D::Error> {
    read_choice(source, COLORS)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeviceList {
    // Before personal lists existed, a linked Mac displayed all recognized
    // peers. Keep that view without copying the Tailscale inventory to disk.
    #[cfg(target_os = "macos")]
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) show_all: bool,
    local_name: String,
    #[serde(
        default,
        deserialize_with = "read_icon",
        skip_serializing_if = "String::is_empty"
    )]
    local_icon: String,
    #[serde(
        default,
        deserialize_with = "read_color",
        skip_serializing_if = "String::is_empty"
    )]
    local_color: String,
    peers: Vec<Selection>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Selection {
    id: String,
    name: String,
    os: String,
    alias: String,
    #[serde(
        default,
        deserialize_with = "read_icon",
        skip_serializing_if = "String::is_empty"
    )]
    icon: String,
    #[serde(
        default,
        deserialize_with = "read_color",
        skip_serializing_if = "String::is_empty"
    )]
    color: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    id: String,
    name: String,
    os: String,
    online: bool,
    can_host: bool,
}

impl From<Device> for Candidate {
    fn from(p: Device) -> Self {
        Self {
            id: p.id,
            name: p.name,
            os: p.os,
            online: p.online,
            can_host: p.can_host,
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Rename,
    Remove,
}

fn valid_alias(input: &str) -> bool {
    let label = input.trim();
    label.chars().count() <= 32
        && !input.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}'
                    | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        && (label.is_empty()
            || label.chars().any(|c| {
                !c.is_whitespace()
                    && (c.escape_debug().count() == 1 || matches!(c, '\'' | '"' | '\\'))
            }))
}

// A damaged list must never expand visibility or reset unrelated settings.
pub fn read_list<'de, D: serde::Deserializer<'de>>(source: D) -> Result<DeviceList, D::Error> {
    let value = serde_json::Value::deserialize(source)?;
    Ok(serde_json::from_value::<DeviceList>(value)
        .ok()
        .filter(|list| {
            let mut ids = HashSet::new();
            list.peers.len() <= MAX_PEERS
                && valid_alias(&list.local_name)
                && list.peers.iter().all(|peer| {
                    tailnet::valid_id(&peer.id)
                        && peer.id != LOCAL
                        && ids.insert(&peer.id)
                        && tailnet::label(&peer.name)
                        && tailnet::os_label(&peer.os) == peer.os
                        && valid_alias(&peer.alias)
                })
        })
        .unwrap_or_default())
}

impl DeviceList {
    #[cfg(target_os = "macos")]
    pub(crate) fn restore_visibility(&mut self, missing: bool, link: Option<&super::Link>) {
        self.show_all = (missing || self.show_all)
            && self.peers.is_empty()
            && link.is_some_and(|server| server.id != LOCAL && tailnet::valid_id(&server.id));
    }

    pub(super) fn is_empty(&self) -> bool {
        #[cfg(target_os = "macos")]
        if self.show_all {
            return false;
        }
        self.peers.is_empty()
    }

    pub(super) fn retain_selected(&self, peers: &mut Vec<Device>) {
        #[cfg(target_os = "macos")]
        if self.show_all {
            peers.retain(|device| device.id != LOCAL);
            return;
        }
        peers.retain(|device| self.peers.iter().any(|p| p.id == device.id));
    }

    fn edit(
        &mut self,
        action: Action,
        id: &str,
        alias: &str,
        icon: Option<&str>,
        color: Option<&str>,
        discovered: &[Device],
    ) -> Result<(), &'static str> {
        if icon.is_some_and(|s| !s.is_empty() && !ICONS.contains(&s)) {
            return Err("Choose an icon from the list.");
        }
        if color.is_some_and(|s| !s.is_empty() && !COLORS.contains(&s)) {
            return Err("Choose a color from the list.");
        }
        let index = self.peers.iter().position(|peer| peer.id == id);
        let missing = "This device is no longer on your list.";
        match action {
            Action::Add => {
                if index.is_some() {
                    return Err("This device is already on your list.");
                }
                if self.peers.len() >= MAX_PEERS {
                    return Err("Remove a device before adding another. The limit is 64.");
                }
                let peer = discovered
                    .iter()
                    .find(|peer| peer.id == id)
                    .ok_or("Device no longer available. Refresh the Tailscale list.")?;
                self.peers.push(Selection {
                    id: peer.id.clone(),
                    name: peer.name.clone(),
                    os: peer.os.clone(),
                    alias: alias.to_owned(),
                    icon: String::new(),
                    color: String::new(),
                });
                #[cfg(target_os = "macos")]
                {
                    self.show_all = false;
                }
            }
            Action::Remove => {
                self.peers.remove(index.ok_or(missing)?);
            }
            Action::Rename => {
                let (name, glyph, tint) = if id == LOCAL {
                    (
                        &mut self.local_name,
                        &mut self.local_icon,
                        &mut self.local_color,
                    )
                } else {
                    let peer = &mut self.peers[index.ok_or(missing)?];
                    (&mut peer.alias, &mut peer.icon, &mut peer.color)
                };
                alias.clone_into(name);
                // Older clients omit these fields. An explicit empty value resets one.
                if let Some(value) = icon {
                    value.clone_into(glyph);
                }
                if let Some(value) = color {
                    value.clone_into(tint);
                }
            }
        }
        Ok(())
    }
}

/// The picker exposes no counters, last-seen timestamps, DNS suffixes or addresses.
#[tauri::command]
pub async fn discover_devices(
    monitor: State<'_, Arc<Monitor>>,
) -> Result<Vec<Candidate>, &'static str> {
    let network = monitor.network(true).await.map_err(NetworkError::message)?;
    Ok(network
        .peers
        .into_iter()
        .filter(|p| p.id != LOCAL)
        .map(Candidate::from)
        .collect())
}

#[tauri::command]
pub async fn edit_device_list(
    engine: State<'_, Arc<Engine>>,
    monitor: State<'_, Arc<Monitor>>,
    action: Action,
    id: String,
    alias: String,
    icon: Option<String>,
    color: Option<String>,
) -> Result<DeviceList, String> {
    if !tailnet::valid_id(&id) || (id == LOCAL && action != Action::Rename) {
        return Err("Choose a device from the list.".into());
    }
    if !valid_alias(&alias) {
        return Err("Use up to 32 characters without control or direction marks.".into());
    }
    // Recheck ownership at add time. Rename and remove must work offline.
    let peers = if action == Action::Add {
        monitor
            .network(true)
            .await
            .map_err(NetworkError::message)?
            .peers
    } else {
        Vec::new()
    };
    engine.edit_device_list(|list| {
        list.edit(
            action,
            &id,
            alias.trim(),
            icon.as_deref(),
            color.as_deref(),
            &peers,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Settings;
    use serde_json::json;

    fn peer(id: &str, name: &str) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
            os: "linux".into(),
            online: false,
            can_host: true,
            last_seen: Some(123),
            sample: None,
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn linked_mac_only_saves_peers_after_explicit_selection() {
        let mut list = DeviceList::default();
        let server = crate::devices::Link {
            id: "server".into(),
            share: false,
        };
        list.restore_visibility(true, Some(&server));
        let inventory = [peer("server", "host"), peer("phone", "spare")];
        let mut visible = inventory.to_vec();
        list.retain_selected(&mut visible);
        assert_eq!(visible.len(), 2);
        assert!(!list.is_empty());
        assert!(list
            .edit(Action::Add, "missing", "", None, None, &inventory)
            .is_err());
        list.edit(
            Action::Rename,
            LOCAL,
            "Desk",
            Some("mini"),
            Some("blue"),
            &[],
        )
        .unwrap();
        assert_eq!(
            serde_json::to_value(&list).unwrap(),
            json!({"showAll":true,"localName":"Desk","localIcon":"mini","localColor":"blue","peers":[]})
        );

        list.edit(Action::Add, "phone", "", None, None, &inventory)
            .unwrap();
        list.retain_selected(&mut visible);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, "phone");
        assert!(serde_json::to_value(&list)
            .unwrap()
            .get("showAll")
            .is_none());
        list.edit(Action::Remove, "phone", "", None, None, &[])
            .unwrap();
        list.retain_selected(&mut visible);
        assert!(visible.is_empty());
        assert!(list.is_empty());
    }

    #[test]
    fn list_starts_empty_and_never_adopts_a_server_or_replacement_by_name() {
        let old = json!({"devices":{"id":"server","share":true},"devices_auto":true});
        let mut settings: Settings = serde_json::from_value(old).unwrap();
        let list = &mut settings.device_list;
        let inventory = [peer("server", "host"), peer("one", "box")];
        let mut visible = inventory.to_vec();
        list.retain_selected(&mut visible);
        assert!(visible.is_empty());
        assert!(list
            .edit(Action::Add, "missing", "", None, None, &inventory)
            .is_err());
        list.edit(Action::Add, "one", "Studio", None, None, &inventory)
            .unwrap();
        assert!(list
            .edit(Action::Add, "one", "duplicate", None, None, &inventory)
            .is_err());
        let mut changed = vec![
            peer("two", "box"),
            peer("one", "renamed"),
            peer("server", "host"),
        ];
        list.retain_selected(&mut changed);
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].name, "renamed");
        let picker = serde_json::to_value(Candidate::from(changed.remove(0))).unwrap();
        assert_eq!(
            picker,
            json!({"id":"one","name":"renamed","os":"linux","canHost":true,"online":false})
        );
        list.edit(Action::Rename, LOCAL, "自宅", None, None, &[])
            .unwrap();
        list.edit(Action::Rename, "one", "Library", None, None, &[])
            .unwrap();
        let saved = serde_json::to_value(&settings).unwrap();
        assert_eq!(
            saved["device_list"],
            json!({"localName":"自宅","peers":[{"id":"one","alias":"Library","name":"box","os":"linux"}]})
        );
        let mut reloaded: Settings = serde_json::from_value(saved).unwrap();
        assert_eq!(reloaded.device_list, settings.device_list);
        reloaded
            .device_list
            .edit(Action::Remove, "one", "", None, None, &[])
            .unwrap();
        assert!(reloaded.device_list.is_empty());
        assert!(reloaded
            .device_list
            .edit(Action::Remove, LOCAL, "", None, None, &[])
            .is_err());
        assert!(reloaded
            .device_list
            .edit(Action::Rename, "one", "unknown", None, None, &[])
            .is_err());
        assert_eq!(reloaded.devices, settings.devices);
        assert!(reloaded.devices_auto);
    }

    #[test]
    fn appearance_is_local_to_each_selection_and_resets_independently() {
        let inventory = [peer("one", "box"), peer("two", "spare")];
        let mut list = DeviceList::default();
        for p in &inventory {
            list.edit(Action::Add, &p.id, "", None, None, &inventory)
                .unwrap();
        }
        list.edit(
            Action::Rename,
            LOCAL,
            "Desk",
            Some("laptop"),
            Some("blue"),
            &[],
        )
        .unwrap();
        list.edit(
            Action::Rename,
            "one",
            "Lab",
            Some("server"),
            Some("violet"),
            &[],
        )
        .unwrap();
        list.edit(Action::Rename, "one", "Studio", None, None, &[])
            .unwrap();
        let saved = serde_json::to_value(&list).unwrap();
        assert_eq!(
            saved,
            json!({
                "localName":"Desk", "localIcon":"laptop", "localColor":"blue",
                "peers":[
                    {"id":"one","name":"box","os":"linux","alias":"Studio","icon":"server","color":"violet"},
                    {"id":"two","name":"spare","os":"linux","alias":""}
                ]
            })
        );
        let settings: Settings = serde_json::from_value(json!({"device_list":saved})).unwrap();
        assert_eq!(settings.device_list, list);

        list.edit(Action::Rename, LOCAL, "Desk", Some(""), None, &[])
            .unwrap();
        list.edit(Action::Rename, "one", "Studio", None, Some(""), &[])
            .unwrap();
        let reset = serde_json::to_value(&list).unwrap();
        assert!(reset.get("localIcon").is_none());
        assert_eq!(reset["localColor"], "blue");
        assert_eq!(reset["peers"][0]["icon"], "server");
        assert!(reset["peers"][0].get("color").is_none());
        list.edit(Action::Remove, "one", "", None, None, &[])
            .unwrap();
        list.edit(Action::Add, "one", "", None, None, &inventory)
            .unwrap();
        assert!(list.peers[1].icon.is_empty());
    }

    #[test]
    fn invalid_appearance_is_ignored_on_load_and_rejected_on_edit() {
        let settings: Settings = serde_json::from_value(json!({"device_list":{
            "localName":"Local","localIcon":{"laptop":null},"localColor":"rose",
            "peers":[
                {"id":"one","name":"box","os":"linux","alias":"Lab","icon":"chip","color":42},
                {"id":"two","name":"spare","os":"linux","alias":"","icon":"future","color":"future"}
            ]
        }}))
        .unwrap();
        let mut list = settings.device_list.clone();
        assert_eq!(list.local_name, "Local");
        assert!(list.local_icon.is_empty());
        assert_eq!(list.local_color, "rose");
        assert_eq!(list.peers[0].alias, "Lab");
        assert_eq!(list.peers[0].icon, "chip");
        assert!(list.peers[0].color.is_empty());
        assert!(list.peers[1].icon.is_empty());
        assert!(list.peers[1].color.is_empty());
        for (icon, color) in [("blue", "green"), ("home", "#123"), ("<svg>", "")] {
            assert!(list
                .edit(
                    Action::Rename,
                    "one",
                    "Changed",
                    Some(icon),
                    Some(color),
                    &[]
                )
                .is_err());
            assert_eq!(list, settings.device_list);
        }
    }

    #[test]
    fn malformed_preferences_never_reset_the_server_or_expand_visibility() {
        let entry = json!({"id":"abc","name":"phone","os":"android","alias":"Handset"});
        for (field, value) in [
            ("name", json!("wrong.client.ts.net")),
            ("id", json!(LOCAL)),
            ("id", json!("../wrong")),
            ("alias", json!("a\u{202e}b")),
            ("os", json!("bad")),
            ("sample", json!({"memory":1})),
        ] {
            let mut bad = entry.clone();
            bad[field] = value;
            let saved = json!({"devices":{"id":"server","share":false},"interval_secs":600,
                "device_list":{"localName":"Local","peers":[bad]}});
            let preferences: Settings = serde_json::from_value(saved).unwrap();
            assert_eq!(preferences.device_list, DeviceList::default());
            assert_eq!(preferences.devices.unwrap().id, "server");
            assert_eq!(preferences.interval_secs, 600);
        }
        let duplicated = json!({"device_list":{"localName":"Local","peers":[entry,entry]}});
        assert!(serde_json::from_value::<Settings>(duplicated)
            .unwrap()
            .device_list
            .is_empty());
        assert!(serde_json::from_str::<Action>("\"connect\"").is_err());
    }

    #[test]
    fn aliases_allow_multilingual_labels_and_reject_direction_and_control_marks() {
        assert!(valid_alias("  🇹🇭 โต๊ะทำงาน  "));
        assert!(valid_alias(""));
        assert!(valid_alias(&"友".repeat(32)));
        assert!(!valid_alias(&"友".repeat(33)));
        for invalid in [
            "a\n",
            "\u{200b}",
            "a\u{2066}b",
            "a\u{202a}b",
            "\0test",
            "\u{200d}",
        ] {
            assert!(!valid_alias(invalid));
        }
    }
}
