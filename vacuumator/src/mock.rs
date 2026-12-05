use miio_v1::{Consumables, FanSpeed, RobotController, RobotState, RobotStatus};
use std::sync::Mutex;

/// In-memory simulated Xiaomi V1 robot for local PC testing.
pub struct MockRobot {
    state: Mutex<RobotStatus>,
}

impl MockRobot {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(RobotStatus {
                state: RobotState::Docked,
                state_code: 8,
                in_cleaning: 0,
                resumable: false,
                error_code: 0,
                battery: 96,
                fan_power: FanSpeed::Medium.as_v1_value(),
                fan_preset: FanSpeed::Medium,
                clean_area_cm2: 0,
                clean_time_sec: 0,
            }),
        }
    }
}

impl RobotController for MockRobot {
    fn status(&self) -> Result<RobotStatus, String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        if s.state == RobotState::Cleaning {
            s.clean_time_sec += 3;
            s.clean_area_cm2 += 450;
            if s.battery > 15 {
                s.battery = s.battery.saturating_sub(0);
            }
        }
        Ok(s.clone())
    }

    fn consumables(&self) -> Result<Consumables, String> {
        Ok(Consumables {
            main_brush_remaining_min: 14200,
            side_brush_remaining_min: 9800,
            filter_remaining_min: 6400,
            sensor_remaining_min: 1500,
        })
    }

    fn start(&self) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.state = RobotState::Cleaning;
        s.state_code = 5;
        s.in_cleaning = 1;
        s.resumable = false;
        Ok(())
    }

    fn pause(&self) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.state = RobotState::Paused;
        s.state_code = 10;
        s.resumable = s.in_cleaning != 0;
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.state = RobotState::Idle;
        s.state_code = 2;
        s.in_cleaning = 0;
        s.resumable = false;
        Ok(())
    }

    fn home(&self) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.state = RobotState::Returning;
        s.state_code = 6;
        s.in_cleaning = 0;
        s.resumable = false;
        Ok(())
    }

    fn locate(&self) -> Result<(), String> {
        eprintln!("[mock] locate: Hi, I'm over here!");
        Ok(())
    }

    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String> {
        let mut s = self.state.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.fan_preset = speed;
        s.fan_power = speed.as_v1_value();
        Ok(())
    }
}
