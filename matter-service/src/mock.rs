use std::sync::Mutex;

use log::info;
use miio_v1::{
    CarpetMode, CleanSummary, ConsumableKind, Consumables, DndConfig, FanSpeed, RobotController,
    RobotState, RobotStatus, TimerEntry, ZoneRect,
};

/// In-memory mock Xiaomi V1 robot for local Matter commissioning tests on PC or robot.
pub struct MockRvcRobot {
    status: Mutex<RobotStatus>,
}

impl MockRvcRobot {
    pub fn new() -> Self {
        Self {
            status: Mutex::new(RobotStatus {
                state: RobotState::Docked,
                state_code: 8,
                in_cleaning: 0,
                resumable: false,
                error_code: 0,
                battery: 95,
                fan_power: FanSpeed::Balanced.as_v1_value(),
                fan_preset: FanSpeed::Balanced,
                clean_area_cm2: 0,
                clean_time_sec: 0,
            }),
        }
    }
}

impl Default for MockRvcRobot {
    fn default() -> Self {
        Self::new()
    }
}

impl RobotController for MockRvcRobot {
    fn status(&self) -> Result<RobotStatus, String> {
        Ok(self.status.lock().unwrap().clone())
    }

    fn consumables(&self) -> Result<Consumables, String> {
        Ok(Consumables {
            main_brush_remaining_min: 12000,
            side_brush_remaining_min: 8000,
            filter_remaining_min: 6000,
            sensor_remaining_min: 1200,
        })
    }

    fn reset_consumable(&self, _kind: ConsumableKind) -> Result<(), String> {
        Ok(())
    }

    fn start(&self) -> Result<(), String> {
        info!("[mock-rvc] start cleaning");
        let mut s = self.status.lock().unwrap();
        s.state = RobotState::Cleaning;
        s.state_code = 5;
        s.in_cleaning = 1;
        Ok(())
    }

    fn pause(&self) -> Result<(), String> {
        info!("[mock-rvc] pause");
        let mut s = self.status.lock().unwrap();
        s.state = RobotState::Paused;
        s.state_code = 10;
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        info!("[mock-rvc] stop");
        let mut s = self.status.lock().unwrap();
        s.state = RobotState::Idle;
        s.state_code = 2;
        s.in_cleaning = 0;
        Ok(())
    }

    fn home(&self) -> Result<(), String> {
        info!("[mock-rvc] return to dock");
        let mut s = self.status.lock().unwrap();
        s.state = RobotState::Returning;
        s.state_code = 6;
        s.in_cleaning = 0;
        Ok(())
    }

    fn locate(&self) -> Result<(), String> {
        info!("[mock-rvc] locate");
        Ok(())
    }

    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String> {
        info!("[mock-rvc] set fan speed -> {:?}", speed);
        let mut s = self.status.lock().unwrap();
        s.fan_preset = speed;
        s.fan_power = speed.as_v1_value();
        Ok(())
    }

    fn goto(&self, _x_mm: i32, _y_mm: i32) -> Result<(), String> {
        Ok(())
    }

    fn zoned_clean(&self, _zones: &[ZoneRect]) -> Result<(), String> {
        Ok(())
    }

    fn poll_map(&self) -> Result<(), String> {
        Ok(())
    }

    fn rc_start(&self) -> Result<(), String> {
        Ok(())
    }

    fn rc_move(&self, _velocity: f64, _angle_deg: f64) -> Result<(), String> {
        Ok(())
    }

    fn rc_end(&self) -> Result<(), String> {
        Ok(())
    }

    fn carpet_mode(&self) -> Result<CarpetMode, String> {
        Ok(CarpetMode {
            enabled: false,
            stall_time: 10,
            current_low: 400,
            current_high: 500,
            current_integral: 450,
        })
    }

    fn set_carpet_mode(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }

    fn dnd(&self) -> Result<DndConfig, String> {
        Ok(DndConfig {
            enabled: false,
            start_hour: 22,
            start_minute: 0,
            end_hour: 8,
            end_minute: 0,
        })
    }

    fn set_dnd(&self, _cfg: &DndConfig) -> Result<(), String> {
        Ok(())
    }

    fn volume(&self) -> Result<u8, String> {
        Ok(80)
    }

    fn set_volume(&self, _volume: u8) -> Result<(), String> {
        Ok(())
    }

    fn test_volume(&self) -> Result<(), String> {
        Ok(())
    }

    fn timers(&self) -> Result<Vec<TimerEntry>, String> {
        Ok(Vec::new())
    }

    fn add_timer(&self, _hour: u8, _minute: u8, _days: &[u8]) -> Result<TimerEntry, String> {
        Err("not implemented in mock-rvc".to_string())
    }

    fn toggle_timer(&self, _id: &str, _enabled: bool) -> Result<(), String> {
        Ok(())
    }

    fn delete_timer(&self, _id: &str) -> Result<(), String> {
        Ok(())
    }

    fn clean_summary(&self) -> Result<CleanSummary, String> {
        Ok(CleanSummary {
            total_time_sec: 0,
            total_area_cm2: 0,
            total_count: 0,
            records: Vec::new(),
        })
    }

    fn set_wifi(&self, _ssid: &str, _password: &str) -> Result<(), String> {
        Ok(())
    }
}
