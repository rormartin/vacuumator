use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Xiaomi V1 fan speed presets (matches `RoborockV1ValetudoRobot.js`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FanSpeed {
    Min,
    Low,
    Medium,
    High,
    Max,
}

impl FanSpeed {
    pub fn as_v1_value(self) -> u32 {
        match self {
            FanSpeed::Min => 1,
            FanSpeed::Low => 38,
            FanSpeed::Medium => 60,
            FanSpeed::High => 75,
            FanSpeed::Max => 100,
        }
    }

    pub fn from_v1_value(val: u32) -> Self {
        match val {
            0..=20 => FanSpeed::Min,
            21..=49 => FanSpeed::Low,
            50..=67 => FanSpeed::Medium,
            68..=87 => FanSpeed::High,
            _ => FanSpeed::Max,
        }
    }

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "min" | "whisper" => Some(FanSpeed::Min),
            "low" | "quiet" => Some(FanSpeed::Low),
            "medium" | "balanced" => Some(FanSpeed::Medium),
            "high" | "turbo" => Some(FanSpeed::High),
            "max" => Some(FanSpeed::Max),
            _ => None,
        }
    }
}

/// High-level robot operational state mapped from Roborock `STATUS_MAP`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RobotState {
    Idle,
    ManualControl,
    Cleaning,
    SpotCleaning,
    ZoneCleaning,
    SegmentCleaning,
    Returning,
    Docked,
    Paused,
    Moving,
    Error,
    Unknown,
}

impl RobotState {
    pub fn from_roborock_code(code: u32) -> Self {
        match code {
            1 | 2 | 3 | 9 | 13 | 14 => RobotState::Idle,
            4 | 7 => RobotState::ManualControl,
            5 => RobotState::Cleaning,
            6 | 25 | 26 => RobotState::Returning,
            8 | 15 | 23 | 100 => RobotState::Docked,
            10 => RobotState::Paused,
            11 => RobotState::SpotCleaning,
            12 | 101 => RobotState::Error,
            16 | 29 => RobotState::Moving,
            17 => RobotState::ZoneCleaning,
            18 => RobotState::SegmentCleaning,
            _ => RobotState::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RobotStatus {
    pub state: RobotState,
    pub state_code: u32,
    pub in_cleaning: u32,
    pub resumable: bool,
    pub error_code: u32,
    pub battery: u32,
    pub fan_power: u32,
    pub fan_preset: FanSpeed,
    pub clean_area_cm2: u64,
    pub clean_time_sec: u64,
}

impl RobotStatus {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = if let Some(arr) = v.as_array() {
            arr.first()?.as_object()?
        } else {
            v.as_object()?
        };

        let state_code = obj.get("state").and_then(Value::as_u64).unwrap_or(0) as u32;
        let state = RobotState::from_roborock_code(state_code);
        let in_cleaning = obj.get("in_cleaning").and_then(Value::as_u64).unwrap_or(0) as u32;
        let resumable = in_cleaning != 0
            && matches!(state, RobotState::Paused | RobotState::Returning | RobotState::Docked);
        let error_code = obj.get("error_code").and_then(Value::as_u64).unwrap_or(0) as u32;
        let battery = obj.get("battery").and_then(Value::as_u64).unwrap_or(0) as u32;
        let fan_power = obj.get("fan_power").and_then(Value::as_u64).unwrap_or(60) as u32;
        let clean_area_cm2 = obj.get("clean_area").and_then(Value::as_u64).unwrap_or(0) / 100;
        let clean_time_sec = obj.get("clean_time").and_then(Value::as_u64).unwrap_or(0);

        Some(Self {
            state,
            state_code,
            in_cleaning,
            resumable,
            error_code,
            battery,
            fan_power,
            fan_preset: FanSpeed::from_v1_value(fan_power),
            clean_area_cm2,
            clean_time_sec,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consumables {
    pub main_brush_remaining_min: u64,
    pub side_brush_remaining_min: u64,
    pub filter_remaining_min: u64,
    pub sensor_remaining_min: u64,
}

impl Consumables {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = if let Some(arr) = v.as_array() {
            arr.first()?.as_object()?
        } else {
            v.as_object()?
        };

        let rem = |field: &str, max_hours: u64| -> u64 {
            let used_sec = obj.get(field).and_then(Value::as_u64).unwrap_or(0);
            let max_min = max_hours * 60;
            max_min.saturating_sub(used_sec / 60)
        };

        Some(Self {
            main_brush_remaining_min: rem("main_brush_work_time", 300),
            side_brush_remaining_min: rem("side_brush_work_time", 200),
            filter_remaining_min: rem("filter_work_time", 150),
            sensor_remaining_min: rem("sensor_dirty_time", 30),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsumableKind {
    MainBrush,
    SideBrush,
    Filter,
    Sensor,
}

impl ConsumableKind {
    pub fn miio_field(self) -> &'static str {
        match self {
            ConsumableKind::MainBrush => "main_brush_work_time",
            ConsumableKind::SideBrush => "side_brush_work_time",
            ConsumableKind::Filter => "filter_work_time",
            ConsumableKind::Sensor => "sensor_dirty_time",
        }
    }

    pub fn from_str_name(s: &str) -> Option<Self> {
        match s {
            "main_brush" => Some(ConsumableKind::MainBrush),
            "side_brush" => Some(ConsumableKind::SideBrush),
            "filter" => Some(ConsumableKind::Filter),
            "sensor" => Some(ConsumableKind::Sensor),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarpetMode {
    pub enabled: bool,
    pub stall_time: i64,
    pub current_low: i64,
    pub current_high: i64,
    pub current_integral: i64,
}

impl CarpetMode {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = v.as_array()?.first()?.as_object()?;
        let enabled = match obj.get("enable") {
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
            _ => false,
        };
        Some(Self {
            enabled,
            stall_time: obj.get("stall_time").and_then(Value::as_i64).unwrap_or(10),
            current_low: obj.get("current_low").and_then(Value::as_i64).unwrap_or(400),
            current_high: obj.get("current_high").and_then(Value::as_i64).unwrap_or(500),
            current_integral: obj
                .get("current_integral")
                .and_then(Value::as_i64)
                .unwrap_or(450),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DndConfig {
    pub enabled: bool,
    pub start_hour: u8,
    pub start_minute: u8,
    pub end_hour: u8,
    pub end_minute: u8,
}

impl DndConfig {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = v.as_array()?.first()?.as_object()?;
        Some(Self {
            enabled: obj.get("enabled").and_then(Value::as_u64).unwrap_or(0) != 0,
            start_hour: obj.get("start_hour").and_then(Value::as_u64).unwrap_or(22) as u8,
            start_minute: obj.get("start_minute").and_then(Value::as_u64).unwrap_or(0) as u8,
            end_hour: obj.get("end_hour").and_then(Value::as_u64).unwrap_or(8) as u8,
            end_minute: obj.get("end_minute").and_then(Value::as_u64).unwrap_or(0) as u8,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanSummary {
    pub total_time_sec: u64,
    pub total_area_cm2: u64,
    pub total_count: u64,
    #[serde(default)]
    pub records: Vec<u64>,
}

impl CleanSummary {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let arr = v.as_array()?;
        if arr.len() < 3 {
            return None;
        }
        let records = arr
            .get(3)
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default();
        Some(Self {
            total_time_sec: arr[0].as_u64().unwrap_or(0),
            total_area_cm2: arr[1].as_u64().unwrap_or(0) / 100,
            total_count: arr[2].as_u64().unwrap_or(0),
            records,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleanRecord {
    pub id: u64,
    pub start_ts: u64,
    pub end_ts: u64,
    pub duration_sec: u64,
    pub area_cm2: u64,
    pub error_code: u32,
    pub complete: bool,
    pub start_type: String,
    pub clean_type: String,
}

impl CleanRecord {
    pub fn from_miio_value(id: u64, v: &Value) -> Option<Self> {
        let row = v.as_array()?.first()?.as_array()?;
        if row.len() < 6 {
            return None;
        }
        let start_ts = row[0].as_u64().unwrap_or(id);
        let end_ts = row[1].as_u64().unwrap_or(start_ts);
        let duration_sec = row[2].as_u64().unwrap_or_else(|| end_ts.saturating_sub(start_ts));
        let area_cm2 = row[3].as_u64().unwrap_or(0) / 100;
        let error_code = row[4].as_u64().unwrap_or(0) as u32;
        let complete = row[5].as_u64().unwrap_or(0) != 0;
        let start_type = match row.get(6).and_then(Value::as_u64) {
            Some(1) => "app",
            Some(2) => "button",
            Some(3) => "schedule",
            _ => "unknown",
        }
        .to_string();
        let clean_type = match row.get(7).and_then(Value::as_u64) {
            Some(1) => "full",
            Some(2) => "zone",
            Some(3) => "segment",
            Some(4) => "spot",
            _ => "full",
        }
        .to_string();
        Some(Self {
            id,
            start_ts,
            end_ts,
            duration_sec,
            area_cm2,
            error_code,
            complete,
            start_type,
            clean_type,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub sid_in_use: u32,
    pub sid_version: u32,
    pub language: String,
    pub location: String,
}

impl VoiceInfo {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = v.as_array()?.first()?.as_object()?;
        let sid_in_use = obj.get("sid_in_use").and_then(Value::as_u64).unwrap_or(0) as u32;
        let sid_version = obj.get("sid_version").and_then(Value::as_u64).unwrap_or(0) as u32;
        let language = obj
            .get("language")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| match sid_in_use {
                1 => "prc".to_string(),
                2 => "tw".to_string(),
                3 => "en".to_string(),
                10000 => "custom".to_string(),
                _ => "unknown".to_string(),
            });
        let location = obj
            .get("location")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Some(Self {
            sid_in_use,
            sid_version,
            language,
            location,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceProgress {
    pub state: u32,
    pub progress: u32,
    pub error: u32,
    pub status: String,
}

impl VoiceProgress {
    pub fn from_miio_value(v: &Value) -> Option<Self> {
        let obj = v.as_array()?.first()?.as_object()?;
        let state = obj.get("state").and_then(Value::as_u64).unwrap_or(0) as u32;
        let progress = obj.get("progress").and_then(Value::as_u64).unwrap_or(0) as u32;
        let error = obj.get("error").and_then(Value::as_u64).unwrap_or(0) as u32;
        let status = if error != 0 {
            match error {
                2 => "download_failed",
                13 => "disk_full",
                _ => "error",
            }
        } else {
            match state {
                1 => "downloading",
                2 => "installing",
                3 => "installed",
                4 => "error",
                _ => "idle",
            }
        }
        .to_string();
        Some(Self {
            state,
            progress,
            error,
            status,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneRect {
    pub x1_mm: i32,
    pub y1_mm: i32,
    pub x2_mm: i32,
    pub y2_mm: i32,
    pub iterations: u8,
}

/// Scheduled run entry backed by V1 `get_timer` / `set_timer` / `upd_timer` / `del_timer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimerEntry {
    pub id: String,
    pub enabled: bool,
    pub cron: String,
    pub hour: u8,
    pub minute: u8,
    /// Days of week (`0` = Sunday .. `6` = Saturday). Empty means every day (`*`).
    pub days: Vec<u8>,
}

impl TimerEntry {
    pub fn build_cron(hour: u8, minute: u8, days: &[u8]) -> String {
        let dow = if days.is_empty() || days.len() >= 7 {
            "*".to_string()
        } else {
            let mut sorted = days.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            sorted
                .into_iter()
                .map(|d| d.to_string())
                .collect::<Vec<_>>()
                .join(",")
        };
        format!("{:02} {:02} * * {}", minute, hour, dow)
    }

    pub fn from_miio_list(v: &Value) -> Vec<Self> {
        let Some(arr) = v.as_array() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in arr {
            let Some(row) = item.as_array() else { continue };
            if row.len() < 3 {
                continue;
            }
            let id = match row[0].as_str() {
                Some(s) => s.to_string(),
                None => row[0].to_string(),
            };
            let enabled = row[1].as_str() == Some("on");
            let cron = row[2]
                .as_array()
                .and_then(|a| a.first())
                .and_then(Value::as_str)
                .unwrap_or("00 09 * * *")
                .to_string();

            let parts: Vec<&str> = cron.split_whitespace().collect();
            let minute = parts.first().and_then(|s| s.parse().ok()).unwrap_or(0);
            let hour = parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(9);
            let days = match parts.get(4).copied() {
                Some("*") | None => Vec::new(),
                Some(d) => d.split(',').filter_map(|p| p.parse::<u8>().ok()).collect(),
            };

            out.push(TimerEntry {
                id,
                enabled,
                cron,
                hour,
                minute,
                days,
            });
        }
        out
    }
}

/// Abstract control interface shared by the real MiIO V1 client and the local mock robot.
pub trait RobotController: Send + Sync {
    fn status(&self) -> Result<RobotStatus, String>;
    fn consumables(&self) -> Result<Consumables, String>;
    fn reset_consumable(&self, kind: ConsumableKind) -> Result<(), String>;
    fn start(&self) -> Result<(), String>;
    fn spot(&self) -> Result<(), String> {
        Err("spot cleaning not supported".to_string())
    }
    fn pause(&self) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn home(&self) -> Result<(), String>;
    fn locate(&self) -> Result<(), String>;
    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String>;

    fn goto(&self, x_mm: i32, y_mm: i32) -> Result<(), String>;
    fn zoned_clean(&self, zones: &[ZoneRect]) -> Result<(), String>;
    fn poll_map(&self) -> Result<(), String>;

    fn rc_start(&self) -> Result<(), String>;
    fn rc_move(&self, velocity: f64, angle_deg: f64) -> Result<(), String>;
    fn rc_end(&self) -> Result<(), String>;

    fn carpet_mode(&self) -> Result<CarpetMode, String>;
    fn set_carpet_mode(&self, enabled: bool) -> Result<(), String>;

    fn dnd(&self) -> Result<DndConfig, String>;
    fn set_dnd(&self, cfg: &DndConfig) -> Result<(), String>;

    fn volume(&self) -> Result<u8, String>;
    fn set_volume(&self, volume: u8) -> Result<(), String>;
    fn test_volume(&self) -> Result<(), String>;

    fn timers(&self) -> Result<Vec<TimerEntry>, String>;
    fn add_timer(&self, hour: u8, minute: u8, days: &[u8]) -> Result<TimerEntry, String>;
    fn toggle_timer(&self, id: &str, enabled: bool) -> Result<(), String>;
    fn delete_timer(&self, id: &str) -> Result<(), String>;

    fn clean_summary(&self) -> Result<CleanSummary, String>;
    fn clean_history(&self) -> Result<Vec<CleanRecord>, String> {
        Ok(Vec::new())
    }
    fn voice_info(&self) -> Result<VoiceInfo, String> {
        Err("voice info not supported".to_string())
    }
    fn voice_progress(&self) -> Result<VoiceProgress, String> {
        Ok(VoiceProgress {
            state: 0,
            progress: 0,
            error: 0,
            status: "idle".to_string(),
        })
    }
    fn install_voice_pack(
        &self,
        _url: Option<&str>,
        _md5: Option<&str>,
        _sid: u32,
        _default_lang: Option<&str>,
    ) -> Result<(), String> {
        Err("voice pack install not supported".to_string())
    }
    fn set_wifi(&self, ssid: &str, password: &str) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_v1_status_consumables_timers_and_summary() {
        let status_json = json!([{
            "state": 5,
            "in_cleaning": 1,
            "error_code": 0,
            "battery": 84,
            "fan_power": 75,
            "clean_area": 1250000,
            "clean_time": 420
        }]);
        let st = RobotStatus::from_miio_value(&status_json).unwrap();
        assert_eq!(st.state, RobotState::Cleaning);
        assert_eq!(st.fan_preset, FanSpeed::High);

        let timers_json = json!([
            ["3549431", "on", ["00 11 * * 1,3,5", ["start_clean", {"repeat": 1}]]],
            ["3549432", "off", ["30 08 * * *", ["start_clean", {}]]]
        ]);
        let timers = TimerEntry::from_miio_list(&timers_json);
        assert_eq!(timers.len(), 2);
        assert_eq!(timers[0].id, "3549431");
        assert!(timers[0].enabled);
        assert_eq!(timers[0].hour, 11);
        assert_eq!(timers[0].minute, 0);
        assert_eq!(timers[0].days, vec![1, 3, 5]);
        assert!(!timers[1].enabled);
        assert!(timers[1].days.is_empty());

        let summary_json = json!([12000, 450000000, 32, [1700000000]]);
        let sum = CleanSummary::from_miio_value(&summary_json).unwrap();
        assert_eq!(sum.total_time_sec, 12000);
        assert_eq!(sum.total_area_cm2, 4500000);
        assert_eq!(sum.total_count, 32);
        assert_eq!(sum.records, vec![1700000000]);

        let rec6 = json!([[1700000000, 1700001800, 1800, 32000000, 0, 1]]);
        let r6 = CleanRecord::from_miio_value(1700000000, &rec6).unwrap();
        assert_eq!(r6.duration_sec, 1800);
        assert_eq!(r6.area_cm2, 320000);
        assert!(r6.complete);
        assert_eq!(r6.clean_type, "full");

        let rec9 = json!([[1700010000, 1700010600, 600, 8500000, 0, 0, 3, 2, 0]]);
        let r9 = CleanRecord::from_miio_value(1700010000, &rec9).unwrap();
        assert!(!r9.complete);
        assert_eq!(r9.start_type, "schedule");
        assert_eq!(r9.clean_type, "zone");

        let voice_json = json!([{"sid_in_use": 3, "sid_version": 5, "language": "en", "location": "de"}]);
        let vi = VoiceInfo::from_miio_value(&voice_json).unwrap();
        assert_eq!(vi.sid_in_use, 3);
        assert_eq!(vi.language, "en");

        let prog_json = json!([{"state": 1, "progress": 65, "error": 0}]);
        let vp = VoiceProgress::from_miio_value(&prog_json).unwrap();
        assert_eq!(vp.status, "downloading");
        assert_eq!(vp.progress, 65);
    }
}
