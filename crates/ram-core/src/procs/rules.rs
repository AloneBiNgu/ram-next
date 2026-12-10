//! Per-account resource rules (new in RAM Next, no upstream keys), kept in the account's Fields so they travel with
//! the account and show in its Fields list. Applied when a client of the account is found (on launch and on
//! detection); the FPS cap is written into `ClientAppSettings.json` right before that account launches.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::control::Priority;
use crate::{AppError, AppResult};

pub const FIELD_PRIORITY: &str = "RAMNext_Priority";
pub const FIELD_AFFINITY: &str = "RAMNext_Affinity";
pub const FIELD_MINIMIZE: &str = "RAMNext_AutoMinimize";
pub const FIELD_TRIM: &str = "RAMNext_AutoTrim";
pub const FIELD_FPS: &str = "RAMNext_MaxFps";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rules {
    pub priority: Option<Priority>,
    /// CPU affinity mask (bit n = logical CPU n).
    pub affinity: Option<u64>,
    /// Minimize the client's window once it appears.
    pub auto_minimize: bool,
    /// Trim the client's working set once its window appears, then every few minutes.
    pub auto_trim: bool,
    /// `DFIntTaskSchedulerTargetFps` for this account's launches.
    pub max_fps: Option<u32>,
}

impl Rules {
    pub fn from_fields(fields: &BTreeMap<String, String>) -> Self {
        let get = |k: &str| fields.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
        Self {
            priority: get(FIELD_PRIORITY).and_then(|v| serde_json::from_value(v.into()).ok()),
            affinity: get(FIELD_AFFINITY).and_then(|v| v.parse().ok()).filter(|&m| m != 0),
            auto_minimize: get(FIELD_MINIMIZE) == Some("true"),
            auto_trim: get(FIELD_TRIM) == Some("true"),
            max_fps: get(FIELD_FPS).and_then(|v| v.parse().ok()).filter(|&f| f > 0),
        }
    }

    /// Writes the rules into `fields`; unset rules remove their key.
    pub fn write_fields(&self, fields: &mut BTreeMap<String, String>) {
        let priority = self
            .priority
            .and_then(|p| serde_json::to_value(p).ok())
            .and_then(|v| v.as_str().map(str::to_owned));
        let values = [
            (FIELD_PRIORITY, priority),
            (FIELD_AFFINITY, self.affinity.map(|m| m.to_string())),
            (FIELD_MINIMIZE, self.auto_minimize.then(|| "true".to_owned())),
            (FIELD_TRIM, self.auto_trim.then(|| "true".to_owned())),
            (FIELD_FPS, self.max_fps.map(|f| f.to_string())),
        ];
        for (k, v) in values {
            match v {
                Some(v) => fields.insert(k.into(), v),
                None => fields.remove(k),
            };
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// An FPS cap or CPU set of 0 is refused (it would stall or starve the client).
    pub fn validate(&self) -> AppResult<()> {
        if self.max_fps == Some(0) || self.affinity == Some(0) {
            return Err(AppError::new("rules_invalid", "FPS and CPU set must be above 0"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_round_trip_through_fields() {
        let mut fields = BTreeMap::from([("SavedPlaceId".to_owned(), "1".to_owned())]);
        assert!(Rules::from_fields(&fields).is_empty());
        let r = Rules {
            priority: Some(Priority::BelowNormal),
            affinity: Some(0b1010),
            auto_minimize: true,
            auto_trim: false,
            max_fps: Some(30),
        };
        r.write_fields(&mut fields);
        assert_eq!(fields[FIELD_PRIORITY], "belowNormal");
        assert_eq!(fields[FIELD_AFFINITY], "10");
        assert!(!fields.contains_key(FIELD_TRIM));
        assert_eq!(Rules::from_fields(&fields), r);
        Rules::default().write_fields(&mut fields);
        assert_eq!(fields.len(), 1, "clearing the rules removes their keys only");
        // Hand-edited junk reads as "no rule".
        fields.insert(FIELD_AFFINITY.into(), "0".into());
        fields.insert(FIELD_PRIORITY.into(), "turbo".into());
        assert!(Rules::from_fields(&fields).is_empty());
    }

    #[test]
    fn zero_fps_or_cpu_set_is_invalid() {
        assert!(Rules::default().validate().is_ok());
        let fps = Rules {
            max_fps: Some(0),
            ..Rules::default()
        };
        let cpu = Rules {
            affinity: Some(0),
            ..Rules::default()
        };
        assert_eq!(fps.validate().unwrap_err().code, "rules_invalid");
        assert_eq!(cpu.validate().unwrap_err().code, "rules_invalid");
        assert!(
            Rules {
                max_fps: Some(30),
                affinity: Some(1),
                ..Rules::default()
            }
            .validate()
            .is_ok()
        );
    }
}
