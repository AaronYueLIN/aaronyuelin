//! Numeric source for the playable room. Presentation-only values
//! (`CAMERA`, lights, routes, `FRAME` crop) stay in `public/config.js`.
//! Every number here is the same literal the live modules use:
//! `config.js` for the room and `physics-rapier.js` / `shot.js` for the
//! ball, drag, and launch. `physics.js` (the custom TOI integrator) is
//! not represented.

use std::f64::consts::PI;

pub const BALL_RADIUS: f64 = 0.11;
pub const CELLS_X: i32 = 5;
pub const CELLS_Y: i32 = 2;
pub const OPENING: f64 = 1.1;
pub const BAR: f64 = 0.07;
pub const BAR_DEPTH: f64 = 0.16;
pub const FLOOR_Y: f64 = 0.0;
pub const REAR_DEPTH: f64 = 2.6;
pub const REAR_Z: f64 = -REAR_DEPTH;

pub const GOAL_WIDTH: f64 = (CELLS_X as f64 + 1.0) * BAR + (CELLS_X as f64) * OPENING;
pub const GOAL_HEIGHT: f64 = (CELLS_Y as f64 + 1.0) * BAR + (CELLS_Y as f64) * OPENING;

pub const ROOM_MIN_X: f64 = -GOAL_WIDTH / 2.0;
pub const ROOM_MAX_X: f64 = GOAL_WIDTH / 2.0;
pub const ROOM_MIN_Z: f64 = REAR_Z;
pub const ROOM_MAX_Z: f64 = 5.0;
pub const ROOM_MAX_Y: f64 = GOAL_HEIGHT;

pub const RESTING_X: f64 = 0.0;
pub const RESTING_Y: f64 = FLOOR_Y + BALL_RADIUS + 2e-4;
pub const RESTING_Z: f64 = 4.05;

pub const G: f64 = 9.81;
pub const H: f64 = 1.0 / 120.0;
pub const MASS: f64 = 0.43;
pub const FRICTION: f64 = 0.55;
pub const RESTITUTION: f64 = 0.80;
pub const BAR_RESTITUTION: f64 = 0.60;
pub const AIR_DENSITY: f64 = 1.204;
pub const DRAG_CD: f64 = 0.25;
/// Quadratic drag constant c in F = −c·|v|·v.
pub const DRAG_C: f64 = 0.5 * AIR_DENSITY * DRAG_CD * PI * BALL_RADIUS * BALL_RADIUS;
pub const ROLL_MU: f64 = 0.035;
pub const ANGULAR_DAMPING: f64 = 0.02;
pub const LINEAR_DAMPING: f64 = 0.0;
pub const HAND_OMEGA: f64 = 22.0;
pub const MAX_SPEED: f64 = 22.0;
pub const WALL_T: f64 = 0.3;

/// Substeps inside one `World::step`, matching `physics-rapier.js`
/// (`iterations < 8` and `remaining` capped at 0.25). Eight steps of `H`
/// is 1/15 s, which is also `app.js` `MAX_FRAME`.
pub const MAX_SUBSTEPS: u32 = 8;
pub const MAX_STEP_DT: f64 = 0.25;

pub const SHOT_CHARGE_MS: f64 = 1150.0;
pub const SHOT_MIN_SPEED: f64 = 4.2;
pub const SHOT_MAX_SPEED: f64 = 14.0;
pub const SHOT_RELEASE_BOOST: f64 = 0.22;
pub const SHOT_MAX_ELEVATION: f64 = 1.1;
pub const SHOT_MIN_ELEVATION: f64 = -0.32;

pub const XG_YAW_SIGMA_RAD: f64 = 2.5 * PI / 180.0;
pub const XG_PITCH_SIGMA_RAD: f64 = 2.5 * PI / 180.0;
pub const XG_SPEED_REL_SIGMA: f64 = 0.04;
pub const XG_MIN_SPEED: f64 = 0.05;
pub const XG_TRIALS: u32 = 128;
pub const XG_MAX_TIME: f64 = 4.0;
pub const XG_CHUNK: u32 = 8;
pub const XG_QUANTIZE_POS: f64 = 0.01;
pub const XG_QUANTIZE_VEL: f64 = 0.02;
pub const XG_SEED_SALT: u32 = 0x51e_0601;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningRect {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
    pub column: i32,
    pub row: i32,
    pub cx: f64,
    pub cy: f64,
}

pub fn cell_column_row(index: i32) -> (i32, i32) {
    (index.rem_euclid(CELLS_X), index.div_euclid(CELLS_X))
}

pub fn opening_rect(index: i32) -> OpeningRect {
    let (column, row) = cell_column_row(index);
    let left = -GOAL_WIDTH / 2.0 + BAR + (column as f64) * (OPENING + BAR);
    let bottom = BAR + (row as f64) * (OPENING + BAR);
    OpeningRect {
        left,
        right: left + OPENING,
        bottom,
        top: bottom + OPENING,
        column,
        row,
        cx: left + OPENING / 2.0,
        cy: bottom + OPENING / 2.0,
    }
}

pub fn opening_at(x: f64, y: f64) -> i32 {
    let n = CELLS_X * CELLS_Y;
    for i in 0..n {
        let r = opening_rect(i);
        if x > r.left && x < r.right && y > r.bottom && y < r.top {
            return i;
        }
    }
    -1
}

pub fn nearest_cell(x: f64, y: f64) -> i32 {
    let n = CELLS_X * CELLS_Y;
    let mut best = 0;
    let mut dist = f64::INFINITY;
    for i in 0..n {
        let r = opening_rect(i);
        let d = (x - r.cx).hypot(y - r.cy);
        if d < dist {
            dist = d;
            best = i;
        }
    }
    best
}

pub fn clamp(value: f64, lo: f64, hi: f64) -> f64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

pub fn clamp01(value: f64) -> f64 {
    clamp(value, 0.0, 1.0)
}

pub fn charge_for_elapsed(elapsed_ms: f64) -> f64 {
    if !elapsed_ms.is_finite() || elapsed_ms <= 0.0 {
        return 0.0;
    }
    clamp01(elapsed_ms / SHOT_CHARGE_MS)
}

pub fn ease_charge(charge: f64) -> f64 {
    let c = clamp01(charge);
    c * c * (3.0 - 2.0 * c)
}

pub fn shot_speed(charge: f64, release: f64) -> f64 {
    let base = SHOT_MIN_SPEED + (SHOT_MAX_SPEED - SHOT_MIN_SPEED) * ease_charge(charge);
    base * (1.0 + SHOT_RELEASE_BOOST * clamp01(release))
}

/// Launch velocity in m/s. `None` when the aim has no horizontal length.
/// Pointer-pixel sampling stays in `shot.js`; this is the shared m/s map.
pub fn launch_from_aim(
    ball: [f64; 3],
    aim: [f64; 3],
    charge: f64,
    release: f64,
) -> Option<[f64; 3]> {
    let dx = aim[0] - ball[0];
    let dy = aim[1] - ball[1];
    let dz = aim[2] - ball[2];
    let horiz = dx.hypot(dz);
    if !(horiz > 1e-6) {
        return None;
    }
    let speed = shot_speed(charge, release);
    let a = (0.5 * 9.81 * horiz * horiz) / (speed * speed);
    let b = -horiz;
    let c = dy + a;
    let disc = b * b - 4.0 * a * c;
    let mut elevation = clamp(dy.atan2(horiz), SHOT_MIN_ELEVATION, SHOT_MAX_ELEVATION);
    if disc >= 0.0 && a > 1e-9 {
        let sq = disc.sqrt();
        let mut roots = [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)];
        roots.sort_by(|u, v| u.partial_cmp(v).unwrap_or(std::cmp::Ordering::Equal));
        let mut angles = [0.0; 2];
        let mut n = 0;
        for u in roots {
            if u.is_finite() && u > 0.0 {
                let angle = u.atan();
                if (-0.32..=SHOT_MAX_ELEVATION).contains(&angle) {
                    angles[n] = angle;
                    n += 1;
                }
            }
        }
        if n > 0 {
            angles[..n].sort_by(|u, v| u.partial_cmp(v).unwrap_or(std::cmp::Ordering::Equal));
            elevation = angles[0];
        }
    }
    elevation = clamp(elevation, SHOT_MIN_ELEVATION, SHOT_MAX_ELEVATION);
    let flat = elevation.cos() * speed;
    Some([
        (dx / horiz) * flat,
        elevation.sin() * speed,
        (dz / horiz) * flat,
    ])
}

/// `Math.round`: half away from −∞ (half toward +∞).
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let y = x.floor();
    let frac = x - y;
    if frac >= 0.5 {
        y + 1.0
    } else {
        y
    }
}

pub fn quantize(value: f64, step: f64) -> f64 {
    if !(step > 0.0) || !value.is_finite() {
        return value;
    }
    js_round(value / step) * step
}

fn js_number(n: f64) -> String {
    if n == 0.0 {
        return "0".to_string();
    }
    if !n.is_finite() {
        return "null".to_string();
    }
    let mut buf = ryu::Buffer::new();
    let s = buf.format_finite(n);
    if let Some(stripped) = s.strip_suffix(".0") {
        return stripped.to_string();
    }
    s.to_string()
}

/// `JSON.stringify` of the object `seedFromShot` hashes. ASCII, fixed key order.
pub fn shot_seed_text(pos: [f64; 3], vel: [f64; 3]) -> String {
    let p = [
        quantize(pos[0], XG_QUANTIZE_POS),
        quantize(pos[1], XG_QUANTIZE_POS),
        quantize(pos[2], XG_QUANTIZE_POS),
    ];
    let v = [
        quantize(vel[0], XG_QUANTIZE_VEL),
        quantize(vel[1], XG_QUANTIZE_VEL),
        quantize(vel[2], XG_QUANTIZE_VEL),
    ];
    format!(
        "{{\"p\":{{\"x\":{},\"y\":{},\"z\":{}}},\"v\":{{\"vx\":{},\"vy\":{},\"vz\":{}}}}}",
        js_number(p[0]),
        js_number(p[1]),
        js_number(p[2]),
        js_number(v[0]),
        js_number(v[1]),
        js_number(v[2]),
    )
}

fn imul(a: u32, b: u32) -> u32 {
    (a as i32).wrapping_mul(b as i32) as u32
}

pub fn hash_seed(text: &str) -> u32 {
    let mut h = XG_SEED_SALT;
    for ch in text.encode_utf16() {
        h = imul(h ^ u32::from(ch), 3_432_918_353);
        let shl = (h as i32).wrapping_shl(13) as u32;
        let shr = h >> 19;
        h = shl | shr;
    }
    h = imul(h ^ (h >> 16), 2_246_822_507);
    h = imul(h ^ (h >> 13), 3_266_489_909);
    h ^ (h >> 16)
}

pub fn seed_from_shot(pos: [f64; 3], vel: [f64; 3]) -> u32 {
    hash_seed(&shot_seed_text(pos, vel))
}

/// `Math.hypot(x, y, z)`. Two-argument `f64::hypot` already matched
/// `Math.hypot(x, y)` on the shot fixtures; the three-argument form does not.
pub fn js_hypot3(v: [f64; 3]) -> f64 {
    let mut max = 0.0_f64;
    let mut saw_nan = false;
    let mut saw_inf = false;
    for value in v {
        if value.is_nan() {
            saw_nan = true;
            continue;
        }
        let abs = value.abs();
        if abs.is_infinite() {
            saw_inf = true;
        }
        if abs > max {
            max = abs;
        }
    }
    if saw_inf {
        return f64::INFINITY;
    }
    if saw_nan {
        return f64::NAN;
    }
    if max == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    for value in v {
        let scaled = value / max;
        sum += scaled * scaled;
    }
    max * sum.sqrt()
}

/// f64 → f32 the way the JS Rapier binding narrows a Number.
#[inline]
pub fn f32_of(value: f64) -> f32 {
    value as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_two_matches_live_javascript() {
        let r = opening_rect(2);
        assert_eq!(r.left, -0.549_999_999_999_999_8);
        assert_eq!(r.right, 0.550_000_000_000_000_3);
        assert_eq!(r.bottom, 0.07);
        assert_eq!(r.top, 1.170_000_000_000_000_2);
        assert_eq!(r.column, 2);
        assert_eq!(r.row, 0);
        assert_eq!(r.cx, 2.220_446_049_250_313e-16);
        assert_eq!(r.cy, 0.620_000_000_000_000_1);
    }

    #[test]
    fn launch_matches_shot_js_fixtures() {
        let fixtures = [
            (
                [0.0, 0.1102, 4.05],
                [0.0, 0.62, 0.0],
                1.0,
                0.0,
                [0.0, 3.173_269_317_666_392_6, -13.635_628_399_071_201],
            ),
            (
                [0.0, 0.1102, 4.05],
                [0.0, 0.62, 0.0],
                0.12,
                0.0,
                [0.0, 0.573_186_094_955_822_7, -4.553_557_639_409_733],
            ),
            (
                [0.4, 0.1102, 3.2],
                [-1.2, 1.8, 0.0],
                0.5,
                0.4,
                [
                    -3.537_488_819_209_292,
                    5.954_553_292_216_493,
                    -7.074_977_638_418_584,
                ],
            ),
            (
                [0.0, 0.1102, 4.05],
                [0.0, 0.05, 0.0],
                0.8,
                1.0,
                [0.0, 1.022_104_037_917_332_7, -15.803_557_913_946_124],
            ),
            (
                [0.0, 1.2, 2.0],
                [0.2, 0.2, 0.0],
                0.0,
                0.0,
                [
                    0.417_071_860_900_356,
                    0.266_753_345_539_539_06,
                    -4.170_718_609_003_559_5,
                ],
            ),
        ];
        for (ball, aim, charge, release, expect) in fixtures {
            let got = launch_from_aim(ball, aim, charge, release).unwrap();
            for i in 0..3 {
                assert!((got[i] - expect[i]).abs() < 1e-9, "{got:?} vs {expect:?}");
            }
        }
        assert!(launch_from_aim([0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 0.0).is_none());
    }

    #[test]
    fn shot_speed_and_charge_match_shot_js() {
        assert_eq!(shot_speed(0.0, 0.0), 4.2);
        assert_eq!(shot_speed(1.0, 0.0), 14.0);
        assert!((shot_speed(0.5, 1.0) - 11.102).abs() < 1e-12);
        assert_eq!(charge_for_elapsed(0.0), 0.0);
        assert!((charge_for_elapsed(575.0) - 0.5).abs() < 1e-15);
        assert_eq!(charge_for_elapsed(1150.0), 1.0);
    }

    #[test]
    fn seed_text_and_hash_match_sim_xg() {
        let text = shot_seed_text([0.0, 0.1102, 4.05], [0.0, 2.0, -8.0]);
        assert_eq!(
            text,
            r#"{"p":{"x":0,"y":0.11,"z":4.05},"v":{"vx":0,"vy":2,"vz":-8}}"#
        );
        assert_eq!(hash_seed(&text), 1_300_239_578);
    }

    #[test]
    fn js_round_half_toward_positive_infinity() {
        assert_eq!(js_round(0.5), 1.0);
        assert_eq!(js_round(1.5), 2.0);
        assert_eq!(js_round(-0.5), 0.0);
        assert_eq!(js_round(-1.5), -1.0);
        assert_eq!(js_round(-0.4), 0.0);
        assert_eq!(js_round(-0.6), -1.0);
    }
}
