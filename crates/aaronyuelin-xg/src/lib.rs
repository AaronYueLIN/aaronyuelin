//! Isolated Monte Carlo over [`aaronyuelin_physics::World`].
//!
//! A trial never borrows the playable body's handles. The caller passes a
//! world built for the job (or resets one workspace world). The PRNG and
//! the seed string match `public/sim-xg.js`.

use aaronyuelin_physics::World;
use aaronyuelin_world::{
    js_hypot3, seed_from_shot, H, XG_CHUNK, XG_MAX_TIME, XG_MIN_SPEED, XG_PITCH_SIGMA_RAD,
    XG_SPEED_REL_SIGMA, XG_TRIALS, XG_YAW_SIGMA_RAD,
};

#[derive(Clone, Copy, Debug)]
pub struct XgError {
    pub yaw_sigma_rad: f64,
    pub pitch_sigma_rad: f64,
    pub speed_rel_sigma: f64,
    pub min_speed: f64,
}

impl Default for XgError {
    fn default() -> Self {
        Self {
            yaw_sigma_rad: XG_YAW_SIGMA_RAD,
            pitch_sigma_rad: XG_PITCH_SIGMA_RAD,
            speed_rel_sigma: XG_SPEED_REL_SIGMA,
            min_speed: XG_MIN_SPEED,
        }
    }
}

#[derive(Clone, Debug)]
pub struct XgSpec {
    pub id: u32,
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub trials: u32,
    pub seed: Option<u32>,
    pub chunk: u32,
    pub max_time: f64,
    pub noise: bool,
    pub error: XgError,
}

impl XgSpec {
    pub fn from_shot(id: u32, pos: [f64; 3], vel: [f64; 3]) -> Self {
        Self {
            id,
            pos,
            vel,
            trials: XG_TRIALS,
            seed: None,
            chunk: XG_CHUNK,
            max_time: XG_MAX_TIME,
            noise: true,
            error: XgError::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct XgProgress {
    pub id: u32,
    pub cancelled: bool,
    pub hits: u32,
    pub trials: u32,
    pub total: u32,
    pub probability: Option<f64>,
    pub seed: u32,
    pub done: bool,
}

pub struct Rng {
    state: u32,
    spare: Option<f64>,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self {
            state: seed,
            spare: None,
        }
    }

    pub fn unit(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let mut x = self.state;
        x = imul(x ^ (x >> 15), x | 1);
        x ^= x.wrapping_add(imul(x ^ (x >> 7), x | 61));
        f64::from(x ^ (x >> 14)) / 4_294_967_296.0
    }

    pub fn gauss(&mut self) -> f64 {
        if let Some(g) = self.spare.take() {
            return g;
        }
        let mut u = 0.0;
        let mut v = 0.0;
        while u == 0.0 {
            u = self.unit();
        }
        while v == 0.0 {
            v = self.unit();
        }
        let mag = (-2.0 * u.ln()).sqrt();
        let z0 = mag * (2.0 * std::f64::consts::PI * v).cos();
        self.spare = Some(mag * (2.0 * std::f64::consts::PI * v).sin());
        z0
    }
}

fn imul(a: u32, b: u32) -> u32 {
    (a as i32).wrapping_mul(b as i32) as u32
}

pub fn perturb_velocity(vel: [f64; 3], rng: &mut Rng, error: XgError) -> [f64; 3] {
    let speed = hypot3(vel);
    if !(speed > 1e-8) {
        return vel;
    }
    let horiz = vel[0].hypot(vel[2]);
    let yaw = vel[0].atan2(-vel[2]);
    let pitch = vel[1].atan2(horiz);
    let yaw2 = yaw + rng.gauss() * error.yaw_sigma_rad;
    let pitch2 = pitch + rng.gauss() * error.pitch_sigma_rad;
    let mut speed2 = speed * (1.0 + rng.gauss() * error.speed_rel_sigma);
    if !(speed2 > error.min_speed) {
        speed2 = error.min_speed;
    }
    let flat = pitch2.cos() * speed2;
    [yaw2.sin() * flat, pitch2.sin() * speed2, -yaw2.cos() * flat]
}

pub fn simulate_one(world: &mut World, pos: [f64; 3], vel: [f64; 3], max_time: f64) -> bool {
    world.place_isolated(pos);
    world.launch(vel[0], vel[1], vel[2]);
    let mut t = 0.0;
    while t < max_time {
        let events = world.step(H);
        t += H;
        if !world.goals().is_empty()
            || events
                .iter()
                .any(|e| matches!(e, aaronyuelin_physics::Event::Goal { .. }))
        {
            return true;
        }
        if events
            .iter()
            .any(|e| matches!(e, aaronyuelin_physics::Event::Settled { .. }))
            || !world.awake()
        {
            return false;
        }
    }
    false
}

pub struct Job {
    spec: XgSpec,
    world: World,
    rng: Rng,
    hits: u32,
    done_trials: u32,
    seed: u32,
    cancel: bool,
}

impl Job {
    pub fn start(spec: XgSpec) -> Self {
        let seed = spec
            .seed
            .unwrap_or_else(|| seed_from_shot(spec.pos, spec.vel));
        Self {
            spec,
            world: World::new(),
            rng: Rng::new(seed),
            hits: 0,
            done_trials: 0,
            seed,
            cancel: false,
        }
    }

    pub fn id(&self) -> u32 {
        self.spec.id
    }

    pub fn cancel(&mut self) {
        self.cancel = true;
    }

    pub fn poll(&mut self, chunk: u32) -> XgProgress {
        if self.cancel {
            return self.progress(true);
        }
        let chunk = chunk.max(1);
        let mut n = 0u32;
        while self.done_trials < self.spec.trials && n < chunk {
            if self.cancel {
                return self.progress(true);
            }
            let noisy = if self.spec.noise {
                perturb_velocity(self.spec.vel, &mut self.rng, self.spec.error)
            } else {
                self.spec.vel
            };
            if simulate_one(&mut self.world, self.spec.pos, noisy, self.spec.max_time) {
                self.hits += 1;
            }
            self.done_trials += 1;
            n += 1;
        }
        self.progress(false)
    }

    pub fn run_all(&mut self) -> XgProgress {
        while self.done_trials < self.spec.trials && !self.cancel {
            self.poll(self.spec.chunk.max(1));
        }
        self.progress(self.cancel)
    }

    fn progress(&self, cancelled_flag: bool) -> XgProgress {
        let cancelled = cancelled_flag || self.cancel;
        let trials = if cancelled && self.done_trials < self.spec.trials {
            self.done_trials
        } else {
            self.done_trials
        };
        let done = !cancelled && self.done_trials >= self.spec.trials;
        let probability = if cancelled || trials == 0 {
            None
        } else {
            Some(f64::from(self.hits) / f64::from(trials))
        };
        XgProgress {
            id: self.spec.id,
            cancelled,
            hits: self.hits,
            trials,
            total: self.spec.trials,
            probability,
            seed: self.seed,
            done,
        }
    }
}

fn hypot3(v: [f64; 3]) -> f64 {
    js_hypot3(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mulberry32_matches_sim_xg() {
        let mut rng = Rng::new(1);
        let got = [rng.unit(), rng.unit(), rng.unit(), rng.unit()];
        let expect = [
            0.627_073_940_588_161_3,
            0.002_735_721_180_215_478,
            0.527_447_039_959_952_2,
            0.981_050_967_471_674_1,
        ];
        for (g, e) in got.iter().zip(expect) {
            assert!((g - e).abs() < 1e-15, "{g} vs {e}");
        }
    }

    #[test]
    fn gauss_matches_sim_xg_for_the_fixture_seed() {
        let mut rng = Rng::new(1_300_239_578);
        let expect = [
            -0.217_498_549_368_685_87,
            -0.315_696_848_175_016_36,
            0.545_285_296_840_579_4,
            -1.143_594_939_853_682,
            -0.539_425_409_636_207_1,
            -1.105_594_129_993_532_3,
        ];
        for e in expect {
            let g = rng.gauss();
            assert!((g - e).abs() < 1e-12, "{g} vs {e}");
        }
    }
}
