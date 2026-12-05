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
            "min" | "quiet" => Some(FanSpeed::Min),
            "low" => Some(FanSpeed::Low),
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

/// Abstract control interface shared by the real MiIO V1 client and the local mock robot.
pub trait RobotController: Send + Sync {
    fn status(&self) -> Result<RobotStatus, String>;
    fn consumables(&self) -> Result<Consumables, String>;
    fn start(&self) -> Result<(), String>;
    fn pause(&self) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn home(&self) -> Result<(), String>;
    fn locate(&self) -> Result<(), String>;
    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_v1_status_and_consumables() {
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
        assert_eq!(st.battery, 84);
        assert_eq!(st.fan_preset, FanSpeed::High);
        assert_eq!(st.clean_area_cm2, 12500);
        assert_eq!(st.clean_time_sec, 420);

        let cons_json = json!([{
            "main_brush_work_time": 36000,
            "side_brush_work_time": 18000,
            "filter_work_time": 7200,
            "sensor_dirty_time": 3600
        }]);
        let c = Consumables::from_miio_value(&cons_json).unwrap();
        assert_eq!(c.main_brush_remaining_min, 17400);
        assert_eq!(c.side_brush_remaining_min, 11700);
        assert_eq!(c.filter_remaining_min, 8880);
        assert_eq!(c.sensor_remaining_min, 1740);
    }
}
