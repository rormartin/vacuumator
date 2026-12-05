use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use miio_v1::{
    mm_to_px, CarpetMode, CleanRecord, CleanSummary, ConsumableKind, Consumables, DndConfig,
    FanSpeed, MapData, PointPx, RobotController, RobotPosePx, RobotState, RobotStatus, TimerEntry,
    VoiceInfo, VoiceProgress, ZoneRect,
};
use std::sync::{Arc, Mutex};

struct MockState {
    status: RobotStatus,
    consumables: Consumables,
    carpet: CarpetMode,
    dnd: DndConfig,
    volume: u8,
    timers: Vec<TimerEntry>,
    next_timer_id: u32,
}

/// In-memory simulated Xiaomi V1 robot for local PC testing.
pub struct MockRobot {
    inner: Mutex<MockState>,
    map: Arc<Mutex<Option<MapData>>>,
}

impl MockRobot {
    pub fn new(map: Arc<Mutex<Option<MapData>>>) -> Self {
        if let Ok(mut g) = map.lock() {
            *g = Some(build_mock_map());
        }
        Self {
            inner: Mutex::new(MockState {
                status: RobotStatus {
                    state: RobotState::Docked,
                    state_code: 8,
                    in_cleaning: 0,
                    resumable: false,
                    error_code: 0,
                    battery: 96,
                    fan_power: FanSpeed::Balanced.as_v1_value(),
                    fan_preset: FanSpeed::Balanced,
                    clean_area_cm2: 0,
                    clean_time_sec: 0,
                },
                consumables: Consumables {
                    main_brush_remaining_min: 14200,
                    side_brush_remaining_min: 9800,
                    filter_remaining_min: 6400,
                    sensor_remaining_min: 1500,
                },
                carpet: CarpetMode {
                    enabled: true,
                    stall_time: 10,
                    current_low: 400,
                    current_high: 500,
                    current_integral: 450,
                },
                dnd: DndConfig {
                    enabled: true,
                    start_hour: 22,
                    start_minute: 0,
                    end_hour: 8,
                    end_minute: 0,
                },
                volume: 75,
                timers: vec![
                    TimerEntry {
                        id: "1001".to_string(),
                        enabled: true,
                        cron: "00 09 * * 1,3,5".to_string(),
                        hour: 9,
                        minute: 0,
                        days: vec![1, 3, 5],
                    },
                    TimerEntry {
                        id: "1002".to_string(),
                        enabled: false,
                        cron: "30 14 * * 0,6".to_string(),
                        hour: 14,
                        minute: 30,
                        days: vec![0, 6],
                    },
                ],
                next_timer_id: 1003,
            }),
            map,
        }
    }
}

/// Generate a realistic 120x90 mock apartment map centered around pixel (512, 512).
pub fn build_mock_map() -> MapData {
    let w = 120usize;
    let h = 90usize;
    let left = 452i32;
    let top = 467i32;
    let mut pixels = vec![0u8; w * h];

    let mut set = |x: usize, y: usize, v: u8| {
        if x < w && y < h {
            pixels[y * w + x] = v;
        }
    };

    // Main floor rectangle
    for y in 6..(h - 6) {
        for x in 6..(w - 6) {
            set(x, y, 2);
        }
    }
    // Outer walls
    for x in 5..=(w - 6) {
        set(x, 5, 1);
        set(x, h - 6, 1);
    }
    for y in 5..=(h - 6) {
        set(5, y, 1);
        set(w - 6, y, 1);
    }
    // Interior partition wall with doorway
    for y in 5..(h - 6) {
        if !(36..=50).contains(&y) {
            set(62, y, 1);
        }
    }
    // Obstacle (table/sofa) in living room
    for y in 18..34 {
        for x in 20..42 {
            set(x, y, if y == 18 || y == 33 || x == 20 || x == 41 { 1 } else { 0 });
        }
    }

    let charger = PointPx {
        x: (left + 12) as f32,
        y: (top + 74) as f32,
    };
    let path = vec![
        charger,
        PointPx { x: (left + 18) as f32, y: (top + 68) as f32 },
        PointPx { x: (left + 48) as f32, y: (top + 68) as f32 },
        PointPx { x: (left + 48) as f32, y: (top + 44) as f32 },
        PointPx { x: (left + 84) as f32, y: (top + 44) as f32 },
        PointPx { x: (left + 84) as f32, y: (top + 24) as f32 },
    ];
    let robot = RobotPosePx {
        x: (left + 84) as f32,
        y: (top + 24) as f32,
        angle_deg: 270.0,
    };

    MapData {
        left,
        top,
        width: w as u32,
        height: h as u32,
        pixels_b64: BASE64.encode(&pixels),
        charger: Some(charger),
        robot: Some(robot),
        goto_target: None,
        path,
        goto_path: Vec::new(),
        goto_predicted_path: Vec::new(),
    }
}

impl RobotController for MockRobot {
    fn status(&self) -> Result<RobotStatus, String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        if matches!(
            s.status.state,
            RobotState::Cleaning | RobotState::ZoneCleaning
        ) {
            s.status.clean_time_sec += 3;
            s.status.clean_area_cm2 += 450;
        }
        Ok(s.status.clone())
    }

    fn consumables(&self) -> Result<Consumables, String> {
        let s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        Ok(s.consumables.clone())
    }

    fn reset_consumable(&self, kind: ConsumableKind) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        match kind {
            ConsumableKind::MainBrush => s.consumables.main_brush_remaining_min = 300 * 60,
            ConsumableKind::SideBrush => s.consumables.side_brush_remaining_min = 200 * 60,
            ConsumableKind::Filter => s.consumables.filter_remaining_min = 150 * 60,
            ConsumableKind::Sensor => s.consumables.sensor_remaining_min = 30 * 60,
        }
        Ok(())
    }

    fn start(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Cleaning;
        s.status.state_code = 5;
        s.status.in_cleaning = 1;
        s.status.resumable = false;
        Ok(())
    }

    fn pause(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Paused;
        s.status.state_code = 10;
        s.status.resumable = s.status.in_cleaning != 0;
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Idle;
        s.status.state_code = 2;
        s.status.in_cleaning = 0;
        s.status.resumable = false;
        Ok(())
    }

    fn home(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Returning;
        s.status.state_code = 6;
        s.status.in_cleaning = 0;
        s.status.resumable = false;
        Ok(())
    }

    fn locate(&self) -> Result<(), String> {
        eprintln!("[mock] locate: Hi, I'm over here!");
        Ok(())
    }

    fn spot(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::SpotCleaning;
        s.status.state_code = 11;
        s.status.in_cleaning = 1;
        Ok(())
    }

    fn set_fan_speed(&self, speed: FanSpeed) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.fan_preset = speed;
        s.status.fan_power = speed.as_v1_value();
        Ok(())
    }

    fn goto(&self, x_mm: i32, y_mm: i32) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Moving;
        s.status.state_code = 16;
        let pt = mm_to_px(x_mm, y_mm);
        if let Ok(mut mg) = self.map.lock() {
            if let Some(m) = mg.as_mut() {
                m.goto_target = Some(pt);
            }
        }
        Ok(())
    }

    fn zoned_clean(&self, zones: &[ZoneRect]) -> Result<(), String> {
        if zones.is_empty() || zones.len() > 5 {
            return Err("zoned_clean requires 1 to 5 zones".to_string());
        }
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::ZoneCleaning;
        s.status.state_code = 17;
        s.status.in_cleaning = 2;
        Ok(())
    }

    fn poll_map(&self) -> Result<(), String> {
        Ok(())
    }

    fn rc_start(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::ManualControl;
        s.status.state_code = 7;
        Ok(())
    }

    fn rc_move(&self, velocity: f64, angle_deg: f64) -> Result<(), String> {
        let v = velocity.clamp(-0.29, 0.29);
        if let Ok(mut mg) = self.map.lock() {
            if let Some(m) = mg.as_mut() {
                if let Some(r) = m.robot.as_mut() {
                    r.angle_deg = (r.angle_deg - angle_deg as f32 + 360.0) % 360.0;
                    let rad = r.angle_deg.to_radians();
                    r.x += (v as f32) * 8.0 * rad.cos();
                    r.y += (v as f32) * 8.0 * rad.sin();
                }
            }
        }
        Ok(())
    }

    fn rc_end(&self) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.status.state = RobotState::Idle;
        s.status.state_code = 2;
        Ok(())
    }

    fn carpet_mode(&self) -> Result<CarpetMode, String> {
        let s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        Ok(s.carpet.clone())
    }

    fn set_carpet_mode(&self, enabled: bool) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.carpet.enabled = enabled;
        Ok(())
    }

    fn dnd(&self) -> Result<DndConfig, String> {
        let s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        Ok(s.dnd.clone())
    }

    fn set_dnd(&self, cfg: &DndConfig) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.dnd = cfg.clone();
        Ok(())
    }

    fn volume(&self) -> Result<u8, String> {
        let s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        Ok(s.volume)
    }

    fn set_volume(&self, volume: u8) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.volume = volume.min(100);
        Ok(())
    }

    fn test_volume(&self) -> Result<(), String> {
        eprintln!("[mock] test_sound_volume");
        Ok(())
    }

    fn timers(&self) -> Result<Vec<TimerEntry>, String> {
        let s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        Ok(s.timers.clone())
    }

    fn add_timer(&self, hour: u8, minute: u8, days: &[u8]) -> Result<TimerEntry, String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        let id = s.next_timer_id.to_string();
        s.next_timer_id += 1;
        let entry = TimerEntry {
            id,
            enabled: true,
            cron: TimerEntry::build_cron(hour, minute, days),
            hour,
            minute,
            days: days.to_vec(),
        };
        s.timers.push(entry.clone());
        Ok(entry)
    }

    fn toggle_timer(&self, id: &str, enabled: bool) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        if let Some(t) = s.timers.iter_mut().find(|t| t.id == id) {
            t.enabled = enabled;
            Ok(())
        } else {
            Err(format!("timer '{}' not found", id))
        }
    }

    fn delete_timer(&self, id: &str) -> Result<(), String> {
        let mut s = self.inner.lock().map_err(|_| "mock lock poisoned".to_string())?;
        s.timers.retain(|t| t.id != id);
        Ok(())
    }

    fn clean_summary(&self) -> Result<CleanSummary, String> {
        Ok(CleanSummary {
            total_time_sec: 187200,
            total_area_cm2: 31_400_000,
            total_count: 142,
            records: vec![1764940800, 1764854400, 1764768000, 1764681600],
        })
    }

    fn clean_history(&self) -> Result<Vec<CleanRecord>, String> {
        Ok(vec![
            CleanRecord {
                id: 1764940800,
                start_ts: 1764940800,
                end_ts: 1764942780,
                duration_sec: 1980,
                area_cm2: 412_000,
                error_code: 0,
                complete: true,
                start_type: "schedule".to_string(),
                clean_type: "full".to_string(),
            },
            CleanRecord {
                id: 1764854400,
                start_ts: 1764854400,
                end_ts: 1764855120,
                duration_sec: 720,
                area_cm2: 148_000,
                error_code: 0,
                complete: true,
                start_type: "app".to_string(),
                clean_type: "zone".to_string(),
            },
            CleanRecord {
                id: 1764768000,
                start_ts: 1764768000,
                end_ts: 1764768240,
                duration_sec: 240,
                area_cm2: 24_000,
                error_code: 0,
                complete: true,
                start_type: "button".to_string(),
                clean_type: "spot".to_string(),
            },
            CleanRecord {
                id: 1764681600,
                start_ts: 1764681600,
                end_ts: 1764682500,
                duration_sec: 900,
                area_cm2: 195_000,
                error_code: 0,
                complete: false,
                start_type: "app".to_string(),
                clean_type: "full".to_string(),
            },
        ])
    }

    fn voice_info(&self) -> Result<VoiceInfo, String> {
        Ok(VoiceInfo {
            sid_in_use: 3,
            sid_version: 5,
            language: "en".to_string(),
            location: "en".to_string(),
        })
    }

    fn voice_progress(&self) -> Result<VoiceProgress, String> {
        Ok(VoiceProgress {
            state: 3,
            progress: 100,
            error: 0,
            status: "installed".to_string(),
        })
    }

    fn install_voice_pack(
        &self,
        url: Option<&str>,
        _md5: Option<&str>,
        sid: u32,
        default_lang: Option<&str>,
    ) -> Result<(), String> {
        eprintln!(
            "[mock] dnld_install_sound sid={} default={:?} url={:?}",
            sid, default_lang, url
        );
        Ok(())
    }

    fn set_wifi(&self, ssid: &str, password: &str) -> Result<(), String> {
        const FORBIDDEN: &[char] = &[';', '\\', '/', '#', '\'', '"'];
        if ssid.is_empty() {
            return Err("SSID cannot be empty".to_string());
        }
        if ssid.chars().any(|c| FORBIDDEN.contains(&c))
            || password.chars().any(|c| FORBIDDEN.contains(&c))
        {
            return Err("SSID and password must not contain ; \\ / # ' or \"".to_string());
        }
        eprintln!("[mock] miIO.config_router ssid={}", ssid);
        Ok(())
    }
}
