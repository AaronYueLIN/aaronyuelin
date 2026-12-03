//! Thin wasm-bindgen facade. JavaScript still owns the frame, the camera,
//! the DOM, and Three.js. This module owns the Rapier world, one step,
//! launch velocity, and an isolated xG job.
//!
//! Pose layout (Float64, 16):
//! px, py, pz, qx, qy, qz, qw, vx, vy, vz, sx, sy, sz, time, shotId, flags.
//! flags bit 0 = awake, bit 1 = supported.
//!
//! Event buffer: `[count, then 16 floats per event]`.
//! type: 1 goal, 2 bar, 3 floor, 4 wall, 5 settled.
//! bar: 1 left, 2 right, 3 divider-v, 4 bottom, 5 top, 6 divider-h.
//! wall kind: 1 floor, 2 ceil, 3 left, 4 right, 5 front, 6 back, 7 bar.
//!
//! Book buffer (28): goal count, 10 goal cells, red count, 10 red cells,
//! last goal cell, last goal time, last bar cell, last bar code, last bar
//! time, last bar speed. A missing last-goal or last-bar cell is -1.

use aaronyuelin_physics::{Event, World};
use aaronyuelin_world::{
    launch_from_aim as launch_aim, opening_rect as opening, BALL_RADIUS, BAR, BAR_DEPTH, CELLS_X,
    CELLS_Y, DRAG_C, FRICTION, G, GOAL_HEIGHT, GOAL_WIDTH, H, HAND_OMEGA, MASS, MAX_SPEED, OPENING,
    RESTING_X, RESTING_Y, RESTING_Z, RESTITUTION, ROLL_MU, ROOM_MAX_X, ROOM_MAX_Y, ROOM_MAX_Z,
    ROOM_MIN_X, ROOM_MIN_Z,
};
use aaronyuelin_xg::{Job, XgError, XgSpec};
use js_sys::Float64Array;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

const EVENT_STRIDE: usize = 16;
const EVENT_CAP: usize = 256;
const BOOK_LEN: usize = 28;

#[wasm_bindgen]
pub struct WasmWorld {
    inner: World,
    pose: Float64Array,
    events: Float64Array,
    book: Float64Array,
}

#[wasm_bindgen]
impl WasmWorld {
    #[wasm_bindgen(constructor)]
    pub fn new() -> WasmWorld {
        WasmWorld {
            inner: World::new(),
            pose: Float64Array::new_with_length(aaronyuelin_physics::POSE_LEN as u32),
            events: Float64Array::new_with_length((1 + EVENT_CAP * EVENT_STRIDE) as u32),
            book: Float64Array::new_with_length(BOOK_LEN as u32),
        }
    }

    pub fn step(&mut self, dt: f64) -> Float64Array {
        let events = self.inner.step(dt);
        self.write_events(&events);
        self.events.clone()
    }

    pub fn pose(&self) -> Float64Array {
        let pose = self.inner.pose();
        copy_into(&self.pose, &pose);
        self.pose.clone()
    }

    pub fn book(&self) -> Float64Array {
        let mut buf = [0.0; BOOK_LEN];
        let goals = self.inner.goals();
        buf[0] = goals.len() as f64;
        for (i, cell) in goals.iter().take(10).enumerate() {
            buf[1 + i] = *cell as f64;
        }
        let reds = self.inner.reds();
        buf[11] = reds.len() as f64;
        for (i, cell) in reds.iter().take(10).enumerate() {
            buf[12 + i] = *cell as f64;
        }
        match self.inner.last_goal() {
            Some((cell, t)) => {
                buf[22] = cell as f64;
                buf[23] = t;
            }
            None => {
                buf[22] = -1.0;
                buf[23] = 0.0;
            }
        }
        match self.inner.last_bar() {
            Some(bar) => {
                buf[24] = bar.cell as f64;
                buf[25] = bar_code(bar.bar) as f64;
                buf[26] = bar.t;
                buf[27] = bar.speed;
            }
            None => {
                buf[24] = -1.0;
                buf[25] = 0.0;
                buf[26] = 0.0;
                buf[27] = 0.0;
            }
        }
        copy_into(&self.book, &buf);
        self.book.clone()
    }

    pub fn awake(&self) -> bool {
        self.inner.awake()
    }

    pub fn time(&self) -> f64 {
        self.inner.time()
    }

    pub fn shot_id(&self) -> u32 {
        self.inner.shot_id()
    }

    pub fn hold(&mut self, x: f64, z: f64) {
        self.inner.hold(finite(x), finite(z));
    }

    pub fn drag(&mut self, x: f64, z: f64) {
        self.inner.drag(finite(x), finite(z));
    }

    pub fn release_hand(&mut self) {
        self.inner.release_hand();
    }

    pub fn let_roll(&mut self) {
        self.inner.let_roll();
    }

    pub fn launch(&mut self, vx: f64, vy: f64, vz: f64) {
        self.inner.launch(vx, vy, vz);
    }

    pub fn reset(&mut self, x: f64, z: f64) {
        self.inner.reset(finite(x), finite(z));
    }

    /// Live `physics-rapier.js` `place` is `hold` and does not apply `y`.
    pub fn place(&mut self, x: f64, y: f64, z: f64) {
        let _ = y;
        self.inner.place(x, y, z);
    }

    fn write_events(&self, events: &[Event]) {
        let n = events.len().min(EVENT_CAP);
        self.events.set_index(0, n as f64);
        for (i, event) in events.iter().take(n).enumerate() {
            let base = 1 + i * EVENT_STRIDE;
            let mut row = [0.0; EVENT_STRIDE];
            match event {
                Event::Goal { cell, t, point } => {
                    row[0] = 1.0;
                    row[1] = *cell as f64;
                    row[2] = *t;
                    row[3] = point[0];
                    row[4] = point[1];
                    row[5] = point[2];
                }
                Event::Bar {
                    cell,
                    bar,
                    rect,
                    point,
                    speed,
                } => {
                    row[0] = 2.0;
                    row[1] = *cell as f64;
                    row[3] = point[0];
                    row[4] = point[1];
                    row[5] = point[2];
                    row[6] = *speed;
                    row[7] = bar_code(bar) as f64;
                    row[8] = rect[0];
                    row[9] = rect[1];
                    row[10] = rect[2];
                    row[11] = rect[3];
                }
                Event::Floor { speed, point } => {
                    row[0] = 3.0;
                    row[3] = point[0];
                    row[4] = point[1];
                    row[5] = point[2];
                    row[6] = *speed;
                    row[13] = 0.0;
                    row[14] = 1.0;
                    row[15] = 0.0;
                }
                Event::Wall { kind, speed, point } => {
                    row[0] = 4.0;
                    row[3] = point[0];
                    row[4] = point[1];
                    row[5] = point[2];
                    row[6] = *speed;
                    row[12] = wall_code(kind) as f64;
                }
                Event::Settled { pos } => {
                    row[0] = 5.0;
                    row[3] = pos[0];
                    row[4] = pos[1];
                    row[5] = pos[2];
                }
            }
            for (k, value) in row.iter().enumerate() {
                self.events.set_index((base + k) as u32, *value);
            }
        }
    }
}

#[wasm_bindgen]
pub fn constants() -> Float64Array {
    f64_array(&[
        BALL_RADIUS,
        H,
        G,
        MASS,
        FRICTION,
        RESTITUTION,
        DRAG_C,
        ROLL_MU,
        HAND_OMEGA,
        MAX_SPEED,
        GOAL_WIDTH,
        GOAL_HEIGHT,
        ROOM_MIN_X,
        ROOM_MAX_X,
        ROOM_MIN_Z,
        ROOM_MAX_Z,
        ROOM_MAX_Y,
        RESTING_X,
        RESTING_Y,
        RESTING_Z,
        OPENING,
        BAR,
        BAR_DEPTH,
        f64::from(CELLS_X),
        f64::from(CELLS_Y),
    ])
}

#[wasm_bindgen]
pub fn opening_rect(index: i32) -> Float64Array {
    let r = opening(index);
    f64_array(&[
        r.left,
        r.right,
        r.bottom,
        r.top,
        f64::from(r.column),
        f64::from(r.row),
        r.cx,
        r.cy,
    ])
}

#[wasm_bindgen]
pub fn launch_from_aim(
    px: f64,
    py: f64,
    pz: f64,
    ax: f64,
    ay: f64,
    az: f64,
    charge: f64,
    release: f64,
) -> Float64Array {
    match launch_aim([px, py, pz], [ax, ay, az], charge, release) {
        Some(v) => f64_array(&v),
        None => Float64Array::new_with_length(0),
    }
}

#[wasm_bindgen]
pub fn xg_start(spec_json: &str) -> u32 {
    let spec = match parse_spec(spec_json) {
        Ok(spec) => spec,
        Err(err) => wasm_bindgen::throw_str(&err),
    };
    let seed = spec
        .seed
        .unwrap_or_else(|| aaronyuelin_world::seed_from_shot(spec.pos, spec.vel));
    let job = Job::start(spec);
    JOB.with(|slot| {
        *slot.borrow_mut() = Some(job);
    });
    seed
}

#[wasm_bindgen]
pub fn xg_poll(chunk: u32) -> Float64Array {
    JOB.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(job) = slot.as_mut() else {
            wasm_bindgen::throw_str("xg_start was not called");
        };
        let progress = job.poll(chunk);
        f64_array(&[
            f64::from(progress.id),
            if progress.cancelled { 1.0 } else { 0.0 },
            f64::from(progress.hits),
            f64::from(progress.trials),
            f64::from(progress.total),
            progress.probability.unwrap_or(f64::NAN),
            f64::from(progress.seed),
            if progress.done { 1.0 } else { 0.0 },
        ])
    })
}

#[wasm_bindgen]
pub fn xg_cancel(id: u32) {
    JOB.with(|slot| {
        if let Some(job) = slot.borrow_mut().as_mut() {
            if job.id() == id {
                job.cancel();
            }
        }
    });
}

#[wasm_bindgen]
pub fn xg_dispose() {
    JOB.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Runs the whole job on the isolated workspace world. `xg_cancel` is
/// observed between chunks when this call's progress hook is not used;
/// the worker should `xg_poll` so the event loop can deliver cancel.
#[wasm_bindgen]
pub fn xg_run(spec_json: &str) -> Float64Array {
    let spec = match parse_spec(spec_json) {
        Ok(spec) => spec,
        Err(err) => wasm_bindgen::throw_str(&err),
    };
    let mut job = Job::start(spec);
    let progress = job.run_all();
    f64_array(&[
        f64::from(progress.id),
        if progress.cancelled { 1.0 } else { 0.0 },
        f64::from(progress.hits),
        f64::from(progress.trials),
        f64::from(progress.total),
        progress.probability.unwrap_or(f64::NAN),
        f64::from(progress.seed),
        if progress.done { 1.0 } else { 0.0 },
    ])
}

thread_local! {
    static JOB: RefCell<Option<Job>> = const { RefCell::new(None) };
}

fn finite(value: f64) -> Option<f64> {
    if value.is_finite() {
        Some(value)
    } else {
        None
    }
}

fn f64_array(data: &[f64]) -> Float64Array {
    let out = Float64Array::new_with_length(data.len() as u32);
    copy_into(&out, data);
    out
}

fn copy_into(dest: &Float64Array, data: &[f64]) {
    for (i, value) in data.iter().enumerate() {
        dest.set_index(i as u32, *value);
    }
}

fn bar_code(name: &str) -> u32 {
    match name {
        "left" => 1,
        "right" => 2,
        "divider-v" => 3,
        "bottom" => 4,
        "top" => 5,
        "divider-h" => 6,
        _ => 0,
    }
}

fn wall_code(kind: &str) -> u32 {
    match kind {
        "floor" => 1,
        "ceil" => 2,
        "left" => 3,
        "right" => 4,
        "front" => 5,
        "back" => 6,
        "bar" => 7,
        _ => 0,
    }
}

fn parse_spec(text: &str) -> Result<XgSpec, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|err| format!("xg spec: {err}"))?;
    let pos = vec3(
        value.get("pos").ok_or("xg spec missing pos")?,
        &["x", "y", "z"],
    )?;
    let vel_src = value.get("vel").ok_or("xg spec missing vel")?;
    let vel = if vel_src.get("vx").is_some() {
        vec3(vel_src, &["vx", "vy", "vz"])?
    } else {
        vec3(vel_src, &["x", "y", "z"])?
    };
    let trials = value.get("trials").and_then(|v| v.as_u64()).unwrap_or(128) as u32;
    let chunk = value.get("chunk").and_then(|v| v.as_u64()).unwrap_or(8) as u32;
    let max_time = value.get("maxTime").and_then(|v| v.as_f64()).unwrap_or(4.0);
    let noise = value.get("noise").and_then(|v| v.as_bool()).unwrap_or(true);
    let seed = value.get("seed").and_then(|v| v.as_u64()).map(|n| n as u32);
    let id = value.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let error = if let Some(err) = value.get("error") {
        XgError {
            yaw_sigma_rad: err
                .get("yawSigmaRad")
                .and_then(|v| v.as_f64())
                .unwrap_or(aaronyuelin_world::XG_YAW_SIGMA_RAD),
            pitch_sigma_rad: err
                .get("pitchSigmaRad")
                .and_then(|v| v.as_f64())
                .unwrap_or(aaronyuelin_world::XG_PITCH_SIGMA_RAD),
            speed_rel_sigma: err
                .get("speedRelSigma")
                .and_then(|v| v.as_f64())
                .unwrap_or(aaronyuelin_world::XG_SPEED_REL_SIGMA),
            min_speed: err
                .get("minSpeed")
                .and_then(|v| v.as_f64())
                .unwrap_or(aaronyuelin_world::XG_MIN_SPEED),
        }
    } else {
        XgError::default()
    };
    let trials = trials.max(1);
    let chunk = chunk.max(1);
    Ok(XgSpec {
        id,
        pos,
        vel,
        trials,
        seed,
        chunk,
        max_time,
        noise,
        error,
    })
}

fn vec3(value: &serde_json::Value, keys: &[&str]) -> Result<[f64; 3], String> {
    if let Some(arr) = value.as_array() {
        if arr.len() >= 3 {
            return Ok([
                arr[0].as_f64().ok_or("xg vector")?,
                arr[1].as_f64().ok_or("xg vector")?,
                arr[2].as_f64().ok_or("xg vector")?,
            ]);
        }
    }
    Ok([
        value
            .get(keys[0])
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("xg missing {}", keys[0]))?,
        value
            .get(keys[1])
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("xg missing {}", keys[1]))?,
        value
            .get(keys[2])
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("xg missing {}", keys[2]))?,
    ])
}
