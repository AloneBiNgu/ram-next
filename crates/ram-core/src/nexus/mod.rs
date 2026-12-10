//! Nexus (upstream "Account Control"): a websocket server that `Nexus.lua`, running in each Roblox client's executor,
//! connects to. Protocol (upstream `Nexus/ControlledAccount.cs`, `Nexus.lua`), kept byte-compatible so the upstream
//! script works unchanged:
//! - connect `ws://host:5242/Nexus?name=<Username>&id=<UserId>&jobId=<JobId>`;
//! - client → server: JSON `{"Name":cmd,"Payload":{..}}` ([`ClientMsg`]), `ping` every second;
//! - server → client: plain text `"<cmd> <rest>"` ([`ServerCmd`]).
//!
//! This module is the pure part (messages, elements, the controlled-account list and its file); [`server`] is the
//! socket side, [`relaunch`] and [`scheduler`] the timers' decisions.

pub mod relaunch;
pub mod scheduler;
pub mod server;

use std::{path::Path, time::SystemTime};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

use crate::{AppError, AppResult, account::Account};

/// Unix milliseconds: the time base of pings, relaunches and the scheduler.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn null_as_empty<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

const fn default_relaunch_delay() -> f64 {
    30.0
}

/// One account in Account Control. Field names and defaults are upstream's (`AccountControlData.json`), so an
/// upstream file reads as is; `UserId` is new (upstream linked by name only).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Controlled {
    pub username: String,
    #[serde(default)]
    pub user_id: u64,
    /// Lua sent as `execute <script>` once the client's first ping arrives.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub auto_execute: String,
    /// Where auto-relaunch joins.
    #[serde(default)]
    pub place_id: u64,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub job_id: String,
    /// Seconds without a ping before a relaunch (upstream's per-account default 30; the global setting replaces it
    /// after each relaunch).
    #[serde(default = "default_relaunch_delay")]
    pub relaunch_delay: f64,
    #[serde(default)]
    pub auto_relaunch: bool,
    /// Ticked in the table: commands without a target and button clicks go to ticked accounts.
    #[serde(default)]
    pub is_checked: bool,
}

impl Controlled {
    pub fn new(a: &Account) -> Self {
        Self {
            username: a.username.clone(),
            user_id: a.user_id,
            auto_execute: String::new(),
            place_id: 0,
            job_id: String::new(),
            relaunch_delay: default_relaunch_delay(),
            auto_relaunch: false,
            is_checked: false,
        }
    }
}

/// Keeps the entries whose account is in the store (upstream dropped unlinked ones on load), filling `UserId` and
/// following renames by id. Duplicates keep the first.
pub fn link(list: Vec<Controlled>, accounts: &[Account]) -> Vec<Controlled> {
    let mut out: Vec<Controlled> = Vec::with_capacity(list.len());
    for mut c in list {
        let found = accounts
            .iter()
            .find(|a| c.user_id != 0 && a.user_id == c.user_id)
            .or_else(|| accounts.iter().find(|a| a.username == c.username));
        let Some(a) = found else { continue };
        if out.iter().any(|o| o.user_id == a.user_id) {
            continue;
        }
        c.user_id = a.user_id;
        c.username.clone_from(&a.username);
        out.push(c);
    }
    out
}

/// Reads upstream's `AccountControlData.json` (or our own file, same format) and keeps the accounts in the store.
pub fn import(json: &str, accounts: &[Account]) -> AppResult<Vec<Controlled>> {
    let list: Vec<Controlled> = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| AppError::new("nexus_import_invalid", e.to_string()))?;
    Ok(link(list, accounts))
}

/// Our list (`data/account_control.json`); a missing file is an empty list.
pub fn load(path: &Path) -> AppResult<Vec<Controlled>> {
    match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).map_err(|e| AppError::new("nexus_file_invalid", e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

pub fn save(path: &Path, list: &[Controlled]) -> AppResult<()> {
    let json = serde_json::to_vec_pretty(list).map_err(|e| AppError::new("nexus_file_invalid", e.to_string()))?;
    crate::fsutil::write_atomic(path, &json)
}

/// Upstream's element defaults: `Size` 75×22, `Margin` 3,2,3,3 (WinForms `Padding`: left, top, right, bottom).
pub const DEFAULT_SIZE: [u32; 2] = [75, 22];
pub const DEFAULT_MARGIN: [i32; 4] = [3, 2, 3, 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ElementKind {
    Button,
    TextBox,
    Label,
    Numeric,
    /// Ends the current row of elements (upstream `SetFlowBreak` on the last one).
    NewLine,
}

/// A control a script created. Elements are shared by every connected client (one panel, as upstream); the first
/// one with a name wins.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Element {
    pub kind: ElementKind,
    pub name: String,
    /// Button/label text, the text box's text, the numeric value as text. The UI writes edits back here, and
    /// `GetText` reads it.
    pub content: String,
    /// Width, height in pixels.
    pub size: [u32; 2],
    pub margin: [i32; 4],
    /// Numeric only.
    pub decimals: u32,
    pub increment: f64,
}

/// One message from `Nexus.lua`.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientMsg {
    Ping,
    Log(String),
    /// Asks for an element's text; answered with `ElementText:<text>`.
    GetText(String),
    SetRelaunch(f64),
    SetAutoRelaunch(bool),
    SetPlaceId(u64),
    SetJobId(String),
    /// Sent as is to every connected client.
    Echo(String),
    Create(Element),
}

/// A payload value as text: upstream read the payload as `Dictionary<string,string>`, so Lua numbers and booleans
/// arrive as their text.
fn text(p: &Map<String, Value>, key: &str) -> Option<String> {
    match p.get(key)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// `"a,b,c"` → numbers; any unreadable part or a wrong count → `None` (the default is used).
fn numbers<T: std::str::FromStr + Copy, const N: usize>(s: Option<String>) -> Option<[T; N]> {
    let parts: Vec<T> = s?.split(',').map(|x| x.trim().parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Parses one client message; anything upstream would ignore (bad JSON, unknown command, missing or unreadable
/// fields) is `None`.
pub fn parse(msg: &str) -> Option<ClientMsg> {
    let v: Value = serde_json::from_str(msg).ok()?;
    let name = v.get("Name")?.as_str()?;
    let empty = Map::new();
    let p = v.get("Payload").and_then(Value::as_object).unwrap_or(&empty);
    let content = || text(p, "Content").filter(|s| !s.is_empty());
    Some(match name {
        "ping" => ClientMsg::Ping,
        "Log" => ClientMsg::Log(text(p, "Content")?),
        "GetText" => ClientMsg::GetText(text(p, "Name")?),
        "SetRelaunch" => ClientMsg::SetRelaunch(
            text(p, "Seconds")?
                .trim()
                .parse()
                .ok()
                .filter(|s: &f64| s.is_finite())?,
        ),
        "SetAutoRelaunch" => ClientMsg::SetAutoRelaunch(content()?.trim().to_ascii_lowercase().parse().ok()?),
        "SetPlaceId" => ClientMsg::SetPlaceId(content()?.trim().parse().ok()?),
        "SetJobId" => ClientMsg::SetJobId(content()?),
        "Echo" => ClientMsg::Echo(content()?),
        "NewLine" => ClientMsg::Create(Element {
            kind: ElementKind::NewLine,
            name: String::new(),
            content: String::new(),
            size: DEFAULT_SIZE,
            margin: DEFAULT_MARGIN,
            decimals: 0,
            increment: 1.0,
        }),
        "CreateButton" | "CreateTextBox" | "CreateLabel" | "CreateNumeric" => {
            let kind = match name {
                "CreateButton" => ElementKind::Button,
                "CreateTextBox" => ElementKind::TextBox,
                "CreateLabel" => ElementKind::Label,
                _ => ElementKind::Numeric,
            };
            let (name, content) = (text(p, "Name")?, text(p, "Content")?);
            let mut e = Element {
                kind,
                name,
                content,
                size: numbers(text(p, "Size")).unwrap_or(DEFAULT_SIZE),
                margin: numbers(text(p, "Margin")).unwrap_or(DEFAULT_MARGIN),
                decimals: 0,
                increment: 1.0,
            };
            if kind == ElementKind::Numeric {
                // Upstream created a numeric only when all three read as numbers.
                let value: f64 = e.content.trim().parse().ok()?;
                e.decimals = text(p, "DecimalPlaces").map_or(Some(0), |d| d.trim().parse().ok())?;
                e.increment = text(p, "Increment").map_or(Some(1.0), |d| d.trim().parse().ok())?;
                e.content = format!("{value:.*}", e.decimals as usize);
            }
            ClientMsg::Create(e)
        }
        _ => return None,
    })
}

/// One message to a client.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerCmd {
    /// Runs Lua in the client (`loadstring`).
    Execute(String),
    Teleport {
        place: u64,
        job: Option<String>,
    },
    Rejoin,
    Mute,
    Unmute,
    /// Low-render mode at this FPS (script default 8).
    Performance(Option<u32>),
    /// Reply to `GetText`.
    ElementText(String),
    ButtonClicked(String),
    /// Any text the user typed (upstream's command box).
    Raw(String),
}

impl ServerCmd {
    /// The text on the wire.
    pub fn text(&self) -> String {
        match self {
            Self::Execute(lua) => format!("execute {lua}"),
            Self::Teleport { place, job: Some(j) } => format!("teleport {place} {j}"),
            Self::Teleport { place, job: None } => format!("teleport {place}"),
            Self::Rejoin => "rejoin".into(),
            Self::Mute => "mute".into(),
            Self::Unmute => "unmute".into(),
            Self::Performance(Some(fps)) => format!("performance {fps}"),
            Self::Performance(None) => "performance".into(),
            Self::ElementText(t) => format!("ElementText:{t}"),
            Self::ButtonClicked(n) => format!("ButtonClicked:{n}"),
            Self::Raw(t) => t.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(msg: &str) -> Element {
        match parse(msg) {
            Some(ClientMsg::Create(e)) => e,
            other => panic!("{msg}: {other:?}"),
        }
    }

    #[test]
    fn parses_every_command_like_upstream() {
        assert_eq!(parse(r#"{"Name":"ping"}"#), Some(ClientMsg::Ping));
        assert_eq!(
            parse(r#"{"Name":"Log","Payload":{"Content":"hi there"}}"#),
            Some(ClientMsg::Log("hi there".into()))
        );
        assert_eq!(
            parse(r#"{"Name":"GetText","Payload":{"Name":"Box"}}"#),
            Some(ClientMsg::GetText("Box".into()))
        );
        // Lua sends numbers as numbers; upstream read them as text.
        assert_eq!(
            parse(r#"{"Name":"SetRelaunch","Payload":{"Seconds":45}}"#),
            Some(ClientMsg::SetRelaunch(45.0))
        );
        assert_eq!(
            parse(r#"{"Name":"SetAutoRelaunch","Payload":{"Content":"true"}}"#),
            Some(ClientMsg::SetAutoRelaunch(true))
        );
        assert_eq!(
            parse(r#"{"Name":"SetAutoRelaunch","Payload":{"Content":"False"}}"#),
            Some(ClientMsg::SetAutoRelaunch(false))
        );
        assert_eq!(
            parse(r#"{"Name":"SetPlaceId","Payload":{"Content":606849621}}"#),
            Some(ClientMsg::SetPlaceId(606_849_621))
        );
        assert_eq!(
            parse(r#"{"Name":"SetJobId","Payload":{"Content":"abc-1"}}"#),
            Some(ClientMsg::SetJobId("abc-1".into()))
        );
        assert_eq!(
            parse(r#"{"Name":"Echo","Payload":{"Content":"yo"}}"#),
            Some(ClientMsg::Echo("yo".into()))
        );
        // Ignored like upstream: unknown command, empty content, bad JSON, bad number.
        for bad in [
            r#"{"Name":"Nope"}"#,
            r#"{"Name":"Echo","Payload":{"Content":""}}"#,
            r#"{"Name":"SetPlaceId","Payload":{"Content":"x"}}"#,
            r#"{"Name":"CreateButton","Payload":{"Name":"B"}}"#,
            r#"{"Name":"CreateNumeric","Payload":{"Name":"N","Content":"x"}}"#,
            "not json",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn elements_take_upstream_defaults() {
        let b = el(r#"{"Name":"CreateButton","Payload":{"Name":"Go","Content":"Go!"}}"#);
        assert_eq!(
            (b.kind, b.name.as_str(), b.content.as_str(), b.size, b.margin),
            (ElementKind::Button, "Go", "Go!", [75, 22], [3, 2, 3, 3])
        );
        let t =
            el(r#"{"Name":"CreateTextBox","Payload":{"Name":"T","Content":"x","Size":"120,30","Margin":"1,2,3,4"}}"#);
        assert_eq!(
            (t.kind, t.size, t.margin),
            (ElementKind::TextBox, [120, 30], [1, 2, 3, 4])
        );
        let bad = el(r#"{"Name":"CreateLabel","Payload":{"Name":"L","Content":"x","Size":"1","Margin":"a,b,c,d"}}"#);
        assert_eq!(
            (bad.kind, bad.size, bad.margin),
            (ElementKind::Label, DEFAULT_SIZE, DEFAULT_MARGIN)
        );
        let n =
            el(r#"{"Name":"CreateNumeric","Payload":{"Name":"N","Content":"2.5","DecimalPlaces":2,"Increment":0.25}}"#);
        assert_eq!(
            (n.kind, n.content.as_str(), n.decimals, n.increment),
            (ElementKind::Numeric, "2.50", 2, 0.25)
        );
        assert_eq!(el(r#"{"Name":"NewLine"}"#).kind, ElementKind::NewLine);
    }

    #[test]
    fn server_commands_on_the_wire() {
        assert_eq!(ServerCmd::Execute("print(1)".into()).text(), "execute print(1)");
        assert_eq!(
            ServerCmd::Teleport {
                place: 1,
                job: Some("j".into())
            }
            .text(),
            "teleport 1 j"
        );
        assert_eq!(ServerCmd::Teleport { place: 1, job: None }.text(), "teleport 1");
        assert_eq!(ServerCmd::Rejoin.text(), "rejoin");
        assert_eq!(ServerCmd::Mute.text(), "mute");
        assert_eq!(ServerCmd::Unmute.text(), "unmute");
        assert_eq!(ServerCmd::Performance(Some(10)).text(), "performance 10");
        assert_eq!(ServerCmd::Performance(None).text(), "performance");
        assert_eq!(ServerCmd::ElementText("x y".into()).text(), "ElementText:x y");
        assert_eq!(ServerCmd::ButtonClicked("Go".into()).text(), "ButtonClicked:Go");
    }
}
