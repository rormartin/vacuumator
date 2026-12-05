use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::io::Read;

pub const MAP_DIMENSION_PIXELS: i32 = 1024;
pub const MAP_DIMENSION_MM: i32 = 51200;
pub const MAP_PIXEL_MM: i32 = 50;

const BLOCK_CHARGER: u16 = 1;
const BLOCK_IMAGE: u16 = 2;
const BLOCK_PATH: u16 = 3;
const BLOCK_GOTO_PATH: u16 = 4;
const BLOCK_GOTO_PREDICTED_PATH: u16 = 5;
const BLOCK_GOTO_TARGET: u16 = 7;
const BLOCK_ROBOT_POSITION: u16 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointPx {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RobotPosePx {
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
}

/// Parsed Roborock `RRMap` data ready for `<canvas>` rendering.
/// Pixel coordinates `(x, y)` are in top-left `0..1024` pixel space (`1 px = 50 mm`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapData {
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    /// Base64-encoded `width * height` grid in top-left display order:
    /// `0` = empty, `1` = wall, `2` = floor.
    pub pixels_b64: String,
    pub charger: Option<PointPx>,
    pub robot: Option<RobotPosePx>,
    pub goto_target: Option<PointPx>,
    pub path: Vec<PointPx>,
    pub goto_path: Vec<PointPx>,
    pub goto_predicted_path: Vec<PointPx>,
}

/// Convert Roborock mm coordinates `(x_mm, y_mm)` to top-left `0..1024` pixel coordinates.
pub fn mm_to_px(x_mm: i32, y_mm: i32) -> PointPx {
    PointPx {
        x: x_mm as f32 / MAP_PIXEL_MM as f32,
        y: (MAP_DIMENSION_MM - y_mm) as f32 / MAP_PIXEL_MM as f32,
    }
}

/// Convert top-left `0..1024` pixel coordinates `(px, py)` to Roborock mm `(x_mm, y_mm)`.
pub fn px_to_mm(px: f32, py: f32) -> (i32, i32) {
    let x_mm = (px * MAP_PIXEL_MM as f32).round() as i32;
    let y_mm = (MAP_DIMENSION_MM as f32 - py * MAP_PIXEL_MM as f32).round() as i32;
    (x_mm, y_mm)
}

const MAX_DECOMPRESSED_MAP_BYTES: u64 = 8 * 1024 * 1024;

/// Parse a raw or gzip-compressed Roborock `RRMap` payload.
pub fn parse_rrmap(raw: &[u8]) -> Result<MapData, String> {
    let data = if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let decoder = GzDecoder::new(raw);
        let mut out = Vec::new();
        decoder
            .take(MAX_DECOMPRESSED_MAP_BYTES + 1)
            .read_to_end(&mut out)
            .map_err(|e| format!("gzip decompress failed: {}", e))?;
        if (out.len() as u64) > MAX_DECOMPRESSED_MAP_BYTES {
            return Err("RRMap payload exceeds size limit".to_string());
        }
        out
    } else {
        raw.to_vec()
    };

    if data.len() < 20 || data[0] != 0x72 || data[1] != 0x72 {
        return Err("invalid RRMap magic or header".to_string());
    }

    let header_len = u16::from_le_bytes([data[2], data[3]]) as usize;
    if header_len < 20 || header_len > data.len() {
        return Err("invalid RRMap header_length".to_string());
    }

    let mut left = 0i32;
    let mut top = 0i32;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut pixels = Vec::new();
    let mut charger = None;
    let mut robot_xy: Option<PointPx> = None;
    let mut robot_angle: Option<f32> = None;
    let mut goto_target = None;
    let mut path = Vec::new();
    let mut goto_path = Vec::new();
    let mut goto_predicted_path = Vec::new();

    let mut offset = header_len;
    while offset + 8 <= data.len() {
        let btype = u16::from_le_bytes([data[offset], data[offset + 1]]);
        let bhlen = u16::from_le_bytes([data[offset + 2], data[offset + 3]]) as usize;
        let bdlen = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;

        let Some(body_start) = offset.checked_add(bhlen) else {
            break;
        };
        let Some(body_end) = body_start.checked_add(bdlen) else {
            break;
        };
        if bhlen < 8 || body_end > data.len() {
            break;
        }
        let body = &data[body_start..body_end];

        match btype {
            BLOCK_CHARGER if bdlen >= 8 => {
                let x = u16::from_le_bytes([body[0], body[1]]) as i32;
                let y = u16::from_le_bytes([body[4], body[5]]) as i32;
                charger = Some(mm_to_px(x, y));
            }
            BLOCK_ROBOT_POSITION if bdlen >= 8 => {
                let x = u16::from_le_bytes([body[0], body[1]]) as i32;
                let y = u16::from_le_bytes([body[4], body[5]]) as i32;
                robot_xy = Some(mm_to_px(x, y));
                if bdlen >= 12 {
                    let raw_angle = i32::from_le_bytes([body[8], body[9], body[10], body[11]]);
                    robot_angle = Some(((-raw_angle + 450).rem_euclid(360)) as f32);
                }
            }
            BLOCK_IMAGE if bhlen >= 24 => {
                let base = if bhlen >= 28 { offset + 12 } else { offset + 8 };
                let raw_top = i32::from_le_bytes([
                    data[base],
                    data[base + 1],
                    data[base + 2],
                    data[base + 3],
                ]);
                let raw_left = i32::from_le_bytes([
                    data[base + 4],
                    data[base + 5],
                    data[base + 6],
                    data[base + 7],
                ]);
                let raw_height = i32::from_le_bytes([
                    data[base + 8],
                    data[base + 9],
                    data[base + 10],
                    data[base + 11],
                ]);
                let raw_width = i32::from_le_bytes([
                    data[base + 12],
                    data[base + 13],
                    data[base + 14],
                    data[base + 15],
                ]);

                if raw_width > 0 && raw_height > 0 {
                    let w = raw_width as usize;
                    let h = raw_height as usize;
                    if let Some(area) = w.checked_mul(h) {
                        if body.len() >= area {
                            left = raw_left;
                            top = MAP_DIMENSION_PIXELS - raw_top - raw_height;
                            width = raw_width as u32;
                            height = raw_height as u32;
                            pixels = vec![0u8; area];

                            // Flip vertically into top-left display coordinates.
                            for row in 0..h {
                                let dst_row = h - 1 - row;
                                for col in 0..w {
                                    let v = body[row * w + col];
                                    let cell = if v == 0 {
                                        0
                                    } else if (v & 0b111) == 1 {
                                        1 // wall
                                    } else {
                                        2 // floor
                                    };
                                    pixels[dst_row * w + col] = cell;
                                }
                            }
                        }
                    }
                }
            }
            BLOCK_PATH | BLOCK_GOTO_PATH | BLOCK_GOTO_PREDICTED_PATH => {
                let mut pts = Vec::with_capacity(bdlen / 4);
                let mut i = 0;
                while i + 4 <= bdlen {
                    let x = u16::from_le_bytes([body[i], body[i + 1]]) as i32;
                    let y = u16::from_le_bytes([body[i + 2], body[i + 3]]) as i32;
                    pts.push(mm_to_px(x, y));
                    i += 4;
                }
                match btype {
                    BLOCK_PATH => path = pts,
                    BLOCK_GOTO_PATH => goto_path = pts,
                    _ => goto_predicted_path = pts,
                }
            }
            BLOCK_GOTO_TARGET if bdlen >= 4 => {
                let x = u16::from_le_bytes([body[0], body[1]]) as i32;
                let y = u16::from_le_bytes([body[2], body[3]]) as i32;
                goto_target = Some(mm_to_px(x, y));
            }
            _ => {}
        }

        offset += bhlen + bdlen;
    }

    // On V1, robot angle is derived from the last two path points when omitted.
    let robot = robot_xy.map(|pos| {
        let angle_deg = robot_angle.unwrap_or_else(|| {
            if path.len() >= 2 {
                let p1 = path[path.len() - 2];
                let p2 = path[path.len() - 1];
                let rad = (p2.y - p1.y).atan2(p2.x - p1.x);
                (rad.to_degrees() + 360.0) % 360.0
            } else {
                0.0
            }
        });
        RobotPosePx {
            x: pos.x,
            y: pos.y,
            angle_deg,
        }
    });

    Ok(MapData {
        left,
        top,
        width,
        height,
        pixels_b64: BASE64.encode(&pixels),
        charger,
        robot,
        goto_target,
        path,
        goto_path,
        goto_predicted_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn parses_gzipped_rrmap_with_image_charger_robot_and_path() {
        let mut raw = Vec::new();
        // Outer 20-byte header
        raw.extend_from_slice(b"rr");
        raw.extend_from_slice(&20u16.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&0u16.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());

        // IMAGE block (2x2: bottom row wall+floor, top row floor+empty)
        raw.extend_from_slice(&BLOCK_IMAGE.to_le_bytes());
        raw.extend_from_slice(&24u16.to_le_bytes());
        raw.extend_from_slice(&4u32.to_le_bytes());
        raw.extend_from_slice(&500i32.to_le_bytes()); // raw_top
        raw.extend_from_slice(&500i32.to_le_bytes()); // left
        raw.extend_from_slice(&2i32.to_le_bytes()); // height
        raw.extend_from_slice(&2i32.to_le_bytes()); // width
        raw.extend_from_slice(&[1, 255, 255, 0]);

        // CHARGER block at (25600, 25600) -> px (512, 512)
        raw.extend_from_slice(&BLOCK_CHARGER.to_le_bytes());
        raw.extend_from_slice(&8u16.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(&25600u32.to_le_bytes());
        raw.extend_from_slice(&25600u32.to_le_bytes());

        // ROBOT_POSITION block at (25650, 25600) -> px (513, 512)
        raw.extend_from_slice(&BLOCK_ROBOT_POSITION.to_le_bytes());
        raw.extend_from_slice(&8u16.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(&25650u32.to_le_bytes());
        raw.extend_from_slice(&25600u32.to_le_bytes());

        let mut enc = GzEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let gz = enc.finish().unwrap();

        let map = parse_rrmap(&gz).unwrap();
        assert_eq!(map.width, 2);
        assert_eq!(map.height, 2);
        assert_eq!(map.left, 500);
        assert_eq!(map.top, 1024 - 500 - 2);
        assert_eq!(map.charger, Some(PointPx { x: 512.0, y: 512.0 }));
        assert_eq!(map.robot.unwrap().x, 513.0);

        let decoded = BASE64.decode(&map.pixels_b64).unwrap();
        // Top display row is raw row 1 ([255, 0] -> [2, 0]); bottom display row is raw row 0 ([1, 255] -> [1, 2]).
        assert_eq!(decoded, vec![2, 0, 1, 2]);

        let (xmm, ymm) = px_to_mm(512.0, 512.0);
        assert_eq!((xmm, ymm), (25600, 25600));
    }
}
