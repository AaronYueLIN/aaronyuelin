//! One Rapier world for the playable ball.
//!
//! This is a port of `public/physics-rapier.js`, using native `rapier3d`
//! 0.36.0 — the Rust revision the vendored `@dimforge/rapier3d-compat@0.21.0`
//! wasm was built from (git `b716d375`). It is not a port of `physics.js`.
//!
//! Live quirks kept on purpose, because changing them would change the feel:
//! - `ActiveEvents.INTERSECTION_EVENTS` is not in this Rapier build. The
//!   live call passes `undefined`, so sensors are created with no active
//!   events and the ball keeps `COLLISION_EVENTS` (`1 | undefined === 1`).
//!   Sensor entries arrive as collision-started events.
//! - The live `EventQueue` is constructed with `autoDrain: true`, so each
//!   Rapier substep clears the queue before integrating. `drainEvents`
//!   therefore only sees the last substep. Goal/settled records pushed
//!   during the loop are kept. A sensor entered on an earlier substep of
//!   the same `step(dt)` is dropped, matching that queue.
//! - A bar contact that fails the speed / no-goal test falls through and
//!   can be reported as a `wall` event. That is the live `if / else if`.
//! - `place` in the live module is `hold`, which forces the resting height.
//!   `place_isolated` is the xG placement (`reset`, then an optional y).

use std::collections::{HashMap, HashSet};

use aaronyuelin_world::{
    f32_of, js_hypot3, nearest_cell, opening_at, opening_rect, BALL_RADIUS, BAR, BAR_RESTITUTION,
    DRAG_C, FRICTION, G, GOAL_HEIGHT, GOAL_WIDTH, H, HAND_OMEGA, MASS, MAX_SPEED, MAX_STEP_DT,
    MAX_SUBSTEPS, RESTING_X, RESTING_Y, RESTING_Z, RESTITUTION, ROLL_MU, ROOM_MAX_X, ROOM_MAX_Y,
    ROOM_MAX_Z, ROOM_MIN_X, ROOM_MIN_Z, WALL_T,
};
use rapier3d::prelude::*;

pub const POSE_LEN: usize = 16;
pub const FLAG_AWAKE: u32 = 1;
pub const FLAG_SUPPORTED: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Floor,
    Ceil,
    Left,
    Right,
    Front,
    Back,
    Bar,
    Sensor,
    Ball,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Floor => "floor",
            Kind::Ceil => "ceil",
            Kind::Left => "left",
            Kind::Right => "right",
            Kind::Front => "front",
            Kind::Back => "back",
            Kind::Bar => "bar",
            Kind::Sensor => "goal-sensor",
            Kind::Ball => "ball",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Orientation {
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug)]
struct Meta {
    kind: Kind,
    bar: Option<&'static str>,
    orientation: Option<Orientation>,
    cell: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LastBar {
    pub cell: i32,
    pub bar: &'static str,
    pub t: f64,
    pub speed: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Goal {
        cell: i32,
        t: f64,
        point: [f64; 3],
    },
    Bar {
        cell: i32,
        bar: &'static str,
        rect: [f64; 4],
        point: [f64; 3],
        speed: f64,
    },
    Floor {
        speed: f64,
        point: [f64; 3],
    },
    Wall {
        kind: &'static str,
        speed: f64,
        point: [f64; 3],
    },
    Settled {
        pos: [f64; 3],
    },
}

struct EventLog {
    collisions: std::sync::Mutex<Vec<CollisionEvent>>,
}

impl EventHandler for EventLog {
    fn handle_collision_event(
        &self,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        event: CollisionEvent,
        _contact_pair: Option<&ContactPair>,
    ) {
        self.collisions.lock().expect("event log").push(event);
    }

    fn handle_contact_force_event(
        &self,
        _dt: Real,
        _bodies: &RigidBodySet,
        _colliders: &ColliderSet,
        _contact_pair: &ContactPair,
        _total_force_magnitude: Real,
    ) {
    }

    fn handle_soft_body_tear_event(&self, _soft_bodies: &SoftBodySet, _event: &SoftBodyTearEvent) {}
}

struct Sim {
    time: f64,
    shot_id: u32,
    goals: Vec<i32>,
    reds: Vec<i32>,
    last_goal: Option<(i32, f64)>,
    last_bar: Option<LastBar>,
    awake: bool,
    settle: f64,
    sensor_cells: HashSet<i32>,
    goal_lock: HashSet<i32>,
    hand: Option<(f64, f64)>,
}

pub struct World {
    physics: PhysicsWorld,
    log: EventLog,
    ball: RigidBodyHandle,
    meta: HashMap<ColliderHandle, Meta>,
    sim: Sim,
}

impl World {
    pub fn new() -> Self {
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, f32_of(-G), 0.0);
        physics.integration_parameters.dt = f32_of(H);
        physics.integration_parameters.num_solver_iterations = 8;

        let mut meta = HashMap::new();
        let width = ROOM_MAX_X - ROOM_MIN_X;
        let depth = ROOM_MAX_Z - ROOM_MIN_Z;
        let mid_z = (ROOM_MIN_Z + ROOM_MAX_Z) / 2.0;

        let mut add_box = |kind: Kind,
                           size: [f64; 3],
                           center: [f64; 3],
                           bar: Option<&'static str>,
                           orientation: Option<Orientation>,
                           cell: Option<i32>| {
            let restitution = if kind == Kind::Bar {
                BAR_RESTITUTION
            } else {
                RESTITUTION
            };
            let collider = ColliderBuilder::cuboid(
                f32_of(size[0] / 2.0),
                f32_of(size[1] / 2.0),
                f32_of(size[2] / 2.0),
            )
            .translation(Vector::new(
                f32_of(center[0]),
                f32_of(center[1]),
                f32_of(center[2]),
            ))
            .friction(f32_of(FRICTION))
            .restitution(f32_of(restitution))
            .restitution_combine_rule(CoefficientCombineRule::Min)
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .build();
            let handle = physics.insert_collider(collider, None);
            meta.insert(
                handle,
                Meta {
                    kind,
                    bar,
                    orientation,
                    cell,
                },
            );
        };

        add_box(
            Kind::Floor,
            [width, 0.2, depth],
            [0.0, -0.1, mid_z],
            None,
            None,
            None,
        );
        add_box(
            Kind::Ceil,
            [width, WALL_T, depth],
            [0.0, ROOM_MAX_Y + WALL_T / 2.0, mid_z],
            None,
            None,
            None,
        );
        add_box(
            Kind::Left,
            [WALL_T, ROOM_MAX_Y, depth],
            [ROOM_MIN_X - WALL_T / 2.0, ROOM_MAX_Y / 2.0, mid_z],
            None,
            None,
            None,
        );
        add_box(
            Kind::Right,
            [WALL_T, ROOM_MAX_Y, depth],
            [ROOM_MAX_X + WALL_T / 2.0, ROOM_MAX_Y / 2.0, mid_z],
            None,
            None,
            None,
        );
        add_box(
            Kind::Front,
            [width, ROOM_MAX_Y, WALL_T],
            [0.0, ROOM_MAX_Y / 2.0, ROOM_MAX_Z + WALL_T / 2.0],
            None,
            None,
            None,
        );
        add_box(
            Kind::Back,
            [width, ROOM_MAX_Y, WALL_T],
            [0.0, ROOM_MAX_Y / 2.0, ROOM_MIN_Z - WALL_T / 2.0],
            None,
            None,
            None,
        );

        for i in 0..=CELLS_X_USIZE {
            let i_f = i as f64;
            let x = -GOAL_WIDTH / 2.0 + i_f * (OPENING_F + BAR_F) + BAR_F / 2.0;
            let bar = if i == 0 {
                "left"
            } else if i == CELLS_X_USIZE {
                "right"
            } else {
                "divider-v"
            };
            add_box(
                Kind::Bar,
                [BAR_F, GOAL_HEIGHT, BAR_DEPTH],
                [x, GOAL_HEIGHT / 2.0, -BAR_DEPTH / 2.0],
                Some(bar),
                Some(Orientation::Vertical),
                None,
            );
        }
        for j in 0..=CELLS_Y_USIZE {
            let j_f = j as f64;
            let y = j_f * (OPENING_F + BAR_F) + BAR_F / 2.0;
            let bar = if j == 0 {
                "bottom"
            } else if j == CELLS_Y_USIZE {
                "top"
            } else {
                "divider-h"
            };
            add_box(
                Kind::Bar,
                [GOAL_WIDTH, BAR_F, BAR_DEPTH],
                [0.0, y, -BAR_DEPTH / 2.0],
                Some(bar),
                Some(Orientation::Horizontal),
                None,
            );
        }

        let cells = aaronyuelin_world::CELLS_X * aaronyuelin_world::CELLS_Y;
        for i in 0..cells {
            let r = opening_rect(i);
            let hx = ((r.right - r.left) / 2.0 - 0.02).max(0.01);
            let hy = ((r.top - r.bottom) / 2.0 - 0.02).max(0.01);
            let collider = ColliderBuilder::cuboid(f32_of(hx), f32_of(hy), f32_of(0.22))
                .translation(Vector::new(f32_of(r.cx), f32_of(r.cy), f32_of(-0.22)))
                .sensor(true)
                .build();
            let handle = physics.insert_collider(collider, None);
            meta.insert(
                handle,
                Meta {
                    kind: Kind::Sensor,
                    bar: None,
                    orientation: None,
                    cell: Some(i),
                },
            );
        }

        let body = RigidBodyBuilder::dynamic()
            .translation(Vector::new(
                f32_of(RESTING_X),
                f32_of(RESTING_Y),
                f32_of(RESTING_Z),
            ))
            .linear_damping(f32_of(aaronyuelin_world::LINEAR_DAMPING))
            .angular_damping(f32_of(aaronyuelin_world::ANGULAR_DAMPING))
            .ccd_enabled(true)
            .build();
        let ball = physics.insert_body(body);
        let ball_collider = ColliderBuilder::ball(f32_of(BALL_RADIUS))
            .mass(f32_of(MASS))
            .friction(f32_of(FRICTION))
            .restitution(f32_of(RESTITUTION))
            .restitution_combine_rule(CoefficientCombineRule::Min)
            .active_events(ActiveEvents::COLLISION_EVENTS)
            .build();
        let ball_collider_handle = physics.insert_collider(ball_collider, Some(ball));
        meta.insert(
            ball_collider_handle,
            Meta {
                kind: Kind::Ball,
                bar: None,
                orientation: None,
                cell: None,
            },
        );

        Self {
            physics,
            log: EventLog {
                collisions: std::sync::Mutex::new(Vec::new()),
            },
            ball,
            meta,
            sim: Sim {
                time: 0.0,
                shot_id: 0,
                goals: Vec::new(),
                reds: Vec::new(),
                last_goal: None,
                last_bar: None,
                awake: true,
                settle: 0.0,
                sensor_cells: HashSet::new(),
                goal_lock: HashSet::new(),
                hand: None,
            },
        }
    }

    pub fn time(&self) -> f64 {
        self.sim.time
    }

    pub fn shot_id(&self) -> u32 {
        self.sim.shot_id
    }

    pub fn awake(&self) -> bool {
        self.sim.awake
    }

    pub fn goals(&self) -> &[i32] {
        &self.sim.goals
    }

    pub fn reds(&self) -> &[i32] {
        &self.sim.reds
    }

    pub fn last_goal(&self) -> Option<(i32, f64)> {
        self.sim.last_goal
    }

    pub fn last_bar(&self) -> Option<&LastBar> {
        self.sim.last_bar.as_ref()
    }

    fn body(&self) -> &RigidBody {
        self.physics.bodies.get(self.ball).expect("ball body")
    }

    fn body_mut(&mut self) -> &mut RigidBody {
        self.physics.bodies.get_mut(self.ball).expect("ball body")
    }

    fn pos(&self) -> [f64; 3] {
        let t = self.body().translation();
        [t.x as f64, t.y as f64, t.z as f64]
    }

    fn vel(&self) -> [f64; 3] {
        let v = self.body().linvel();
        [v.x as f64, v.y as f64, v.z as f64]
    }

    fn spin(&self) -> [f64; 3] {
        let a = self.body().angvel();
        [a.x as f64, a.y as f64, a.z as f64]
    }

    fn quat(&self) -> [f64; 4] {
        let q = self.body().rotation();
        [q.x as f64, q.y as f64, q.z as f64, q.w as f64]
    }

    pub fn supported(&self) -> bool {
        let p = self.pos();
        let v = self.vel();
        p[1] <= RESTING_Y + 0.004 && v[1].abs() < 0.08
    }

    pub fn pose(&self) -> [f64; POSE_LEN] {
        let p = self.pos();
        let q = self.quat();
        let v = self.vel();
        let s = self.spin();
        let mut flags = 0u32;
        if self.sim.awake {
            flags |= FLAG_AWAKE;
        }
        if self.supported() {
            flags |= FLAG_SUPPORTED;
        }
        [
            p[0],
            p[1],
            p[2],
            q[0],
            q[1],
            q[2],
            q[3],
            v[0],
            v[1],
            v[2],
            s[0],
            s[1],
            s[2],
            self.sim.time,
            self.sim.shot_id as f64,
            flags as f64,
        ]
    }

    fn set_translation(&mut self, x: f64, y: f64, z: f64) {
        self.body_mut()
            .set_translation(Vector::new(f32_of(x), f32_of(y), f32_of(z)), true);
    }

    fn set_linvel(&mut self, v: [f64; 3]) {
        self.body_mut()
            .set_linvel(Vector::new(f32_of(v[0]), f32_of(v[1]), f32_of(v[2])), true);
    }

    fn set_angvel(&mut self, v: [f64; 3]) {
        self.body_mut().set_angvel(
            AngVector::new(f32_of(v[0]), f32_of(v[1]), f32_of(v[2])),
            true,
        );
    }

    fn set_quat(&mut self, q: [f64; 4]) {
        self.body_mut().set_rotation(
            Rotation::from_xyzw(f32_of(q[0]), f32_of(q[1]), f32_of(q[2]), f32_of(q[3])),
            true,
        );
    }

    fn clear_shot(&mut self) {
        self.sim.goals.clear();
        self.sim.reds.clear();
        self.sim.last_goal = None;
        self.sim.last_bar = None;
        self.sim.goal_lock.clear();
        self.sim.sensor_cells.clear();
        self.sim.settle = 0.0;
    }

    pub fn hold(&mut self, x: Option<f64>, z: Option<f64>) {
        let t = self.pos();
        let x = x.filter(|n| n.is_finite()).unwrap_or(t[0]);
        let z = z.filter(|n| n.is_finite()).unwrap_or(t[2]);
        let dx = x - t[0];
        let dz = z - t[2];
        self.set_translation(x, RESTING_Y, z);
        self.set_linvel([0.0, 0.0, 0.0]);
        self.set_angvel([0.0, 0.0, 0.0]);
        let dist = dx.hypot(dz);
        if dist > 1e-8 {
            let q = self.quat();
            let angle = dist / BALL_RADIUS;
            let s = (angle / 2.0).sin();
            let dq = [dz / dist * s, 0.0, -dx / dist * s, (angle / 2.0).cos()];
            self.set_quat(mul_quat(q, dq));
        }
        self.body_mut().wake_up(true);
        self.sim.awake = true;
        self.sim.settle = 0.0;
    }

    pub fn drag(&mut self, x: Option<f64>, z: Option<f64>) {
        let t = self.pos();
        let x = match x.filter(|n| n.is_finite()) {
            Some(x) => x.clamp(ROOM_MIN_X + BALL_RADIUS, ROOM_MAX_X - BALL_RADIUS),
            None => t[0],
        };
        let z = match z.filter(|n| n.is_finite()) {
            Some(z) => z.clamp(ROOM_MIN_Z + BALL_RADIUS, ROOM_MAX_Z - BALL_RADIUS),
            None => t[2],
        };
        self.sim.hand = Some((x, z));
        self.body_mut().wake_up(true);
        self.sim.awake = true;
        self.sim.settle = 0.0;
    }

    pub fn release_hand(&mut self) {
        self.sim.hand = None;
    }

    pub fn reset(&mut self, x: Option<f64>, z: Option<f64>) {
        self.sim.hand = None;
        let x = x.filter(|n| n.is_finite()).unwrap_or(RESTING_X);
        let z = z.filter(|n| n.is_finite()).unwrap_or(RESTING_Z);
        self.set_translation(x, RESTING_Y, z);
        self.set_linvel([0.0, 0.0, 0.0]);
        self.set_angvel([0.0, 0.0, 0.0]);
        self.set_quat([0.0, 0.0, 0.0, 1.0]);
        self.body_mut().wake_up(true);
        self.sim.time = 0.0;
        self.sim.shot_id = 0;
        self.sim.awake = true;
        self.sim.settle = 0.0;
        self.clear_shot();
    }

    /// Live `place` is `hold` and ignores y. See the module note.
    pub fn place(&mut self, x: f64, _y: f64, z: f64) {
        self.hold(Some(x), Some(z));
    }

    /// `sim-xg.js` `placeIsolated`: reset, then lift y when it is not resting.
    pub fn place_isolated(&mut self, pos: [f64; 3]) {
        let x = if pos[0].is_finite() {
            pos[0]
        } else {
            RESTING_X
        };
        let z = if pos[2].is_finite() {
            pos[2]
        } else {
            RESTING_Z
        };
        self.reset(Some(x), Some(z));
        let y = if pos[1].is_finite() {
            pos[1]
        } else {
            RESTING_Y
        };
        if (y - RESTING_Y).abs() > 1e-6 {
            let t = self.pos();
            self.set_translation(t[0], y, t[2]);
        }
    }

    pub fn let_roll(&mut self) {
        self.sim.hand = None;
        let mut v = self.vel();
        let speed = hypot3(v);
        if speed > MAX_SPEED {
            let k = MAX_SPEED / speed;
            v = [v[0] * k, v[1] * k, v[2] * k];
            self.set_linvel(v);
        }
        self.body_mut().wake_up(true);
        self.sim.shot_id = self.sim.shot_id.wrapping_add(1);
        self.sim.awake = true;
        self.sim.settle = 0.0;
        self.clear_shot();
    }

    pub fn launch(&mut self, vx: f64, vy: f64, vz: f64) {
        self.sim.hand = None;
        let mut vx = if vx.is_finite() { vx } else { 0.0 };
        let mut vy = if vy.is_finite() { vy } else { 0.0 };
        let mut vz = if vz.is_finite() { vz } else { 0.0 };
        // `Math.hypot(vx, vy, vz)`.
        let speed = hypot3([vx, vy, vz]);
        if speed > MAX_SPEED {
            let k = MAX_SPEED / speed;
            vx *= k;
            vy *= k;
            vz *= k;
        }
        self.set_linvel([vx, vy, vz]);
        let planar = vx.hypot(vz);
        if planar > 1e-8 {
            self.set_angvel([vz / BALL_RADIUS, 0.0, -vx / BALL_RADIUS]);
        } else {
            self.set_angvel([0.0, 0.0, 0.0]);
        }
        self.sim.shot_id = self.sim.shot_id.wrapping_add(1);
        self.body_mut().wake_up(true);
        self.sim.awake = true;
        self.sim.settle = 0.0;
        self.clear_shot();
    }

    fn apply_forces(&mut self) {
        self.body_mut().reset_forces(true);
        let v = self.vel();
        let p = self.pos();
        let speed = hypot3(v);
        let mut fx = 0.0;
        let mut fy = 0.0;
        let mut fz = 0.0;
        if speed > 1e-6 {
            fx -= DRAG_C * speed * v[0];
            fy -= DRAG_C * speed * v[1];
            fz -= DRAG_C * speed * v[2];
        }
        let on_floor = p[1] <= RESTING_Y + 0.003 && v[1].abs() < 0.15;
        let planar = v[0].hypot(v[2]);
        if on_floor && planar > 1e-4 {
            let f = ROLL_MU * MASS * G;
            fx -= f * v[0] / planar;
            fz -= f * v[2] / planar;
        }
        if let Some((hx, hz)) = self.sim.hand {
            let k = MASS * HAND_OMEGA * HAND_OMEGA;
            let c = 2.0 * MASS * HAND_OMEGA;
            fx += k * (hx - p[0]) - c * v[0];
            fz += k * (hz - p[2]) - c * v[2];
        }
        if fx != 0.0 || fy != 0.0 || fz != 0.0 {
            self.body_mut()
                .add_force(Vector::new(f32_of(fx), f32_of(fy), f32_of(fz)), true);
        }
    }

    pub fn step(&mut self, dt: f64) -> Vec<Event> {
        let mut events = Vec::new();
        let mut remaining = dt.max(0.0).min(MAX_STEP_DT);
        let mut iterations = 0u32;
        while remaining > 1e-9 && iterations < MAX_SUBSTEPS {
            let h = remaining.min(H);
            self.apply_forces();
            self.physics.integration_parameters.dt = f32_of(h);
            // Live `EventQueue(true)` clears itself before every substep.
            self.log.collisions.lock().expect("event log").clear();
            self.physics.step_with_events(&(), &self.log);
            self.sim.time += h;
            remaining -= h;
            iterations += 1;

            let p = self.pos();
            let v = self.vel();
            if p[2] <= 0.0 {
                let cell = opening_at(p[0], p[1]);
                if cell >= 0 && self.sim.sensor_cells.contains(&cell) && whole_ball_inside(cell, p)
                {
                    self.emit_goal(cell, p, &mut events);
                }
            }
            let speed = hypot3(v);
            let on_floor = p[1] <= RESTING_Y + 0.005 && v[1].abs() < 0.1;
            if self.sim.hand.is_none() && on_floor && speed < 0.06 {
                self.sim.settle += h;
            } else {
                self.sim.settle = 0.0;
            }
            if self.sim.settle > 0.35 && self.sim.awake {
                self.set_linvel([0.0, 0.0, 0.0]);
                self.set_angvel([0.0, 0.0, 0.0]);
                self.body_mut().sleep();
                self.sim.awake = false;
                events.push(Event::Settled { pos: p });
            }
        }
        self.drain_collisions(&mut events);
        if !self.sim.awake {
            return events;
        }
        self.sim.awake = !self.body().is_sleeping();
        events
    }

    fn emit_goal(&mut self, cell: i32, p: [f64; 3], events: &mut Vec<Event>) {
        if !self.sim.goal_lock.insert(cell) {
            return;
        }
        self.sim.goals.push(cell);
        self.sim.last_goal = Some((cell, self.sim.time));
        self.sim.reds.retain(|c| *c != cell);
        events.push(Event::Goal {
            cell,
            t: self.sim.time,
            point: p,
        });
    }

    fn drain_collisions(&mut self, events: &mut Vec<Event>) {
        let queued = {
            let mut guard = self.log.collisions.lock().expect("event log");
            std::mem::take(&mut *guard)
        };
        for event in queued {
            let CollisionEvent::Started(h1, h2, _) = event else {
                continue;
            };
            let Some(a) = self.meta.get(&h1).copied() else {
                continue;
            };
            let Some(b) = self.meta.get(&h2).copied() else {
                continue;
            };
            let other = if a.kind == Kind::Ball {
                b
            } else if b.kind == Kind::Ball {
                a
            } else {
                continue;
            };
            if other.kind == Kind::Sensor {
                if let Some(cell) = other.cell {
                    self.sim.sensor_cells.insert(cell);
                }
                continue;
            }
            let p = self.pos();
            let speed = hypot3(self.vel());
            if other.kind == Kind::Bar && speed > 0.8 && self.sim.goals.is_empty() {
                let Some(bar) = other.bar else {
                    continue;
                };
                let cell = nearest_cell(p[0], p[1]);
                if self.sim.reds.contains(&cell) {
                    continue;
                }
                self.sim.reds.push(cell);
                let r = opening_rect(cell);
                let rect = if other.orientation == Some(Orientation::Vertical) {
                    [p[0] - BAR / 2.0, p[0] + BAR / 2.0, r.bottom, r.top]
                } else {
                    [r.left, r.right, p[1] - BAR / 2.0, p[1] + BAR / 2.0]
                };
                self.sim.last_bar = Some(LastBar {
                    cell,
                    bar,
                    t: self.sim.time,
                    speed,
                });
                events.push(Event::Bar {
                    cell,
                    bar,
                    rect,
                    point: p,
                    speed,
                });
            } else if other.kind == Kind::Floor && speed > 0.5 {
                events.push(Event::Floor { speed, point: p });
            } else if other.kind != Kind::Ball && other.kind != Kind::Sensor && speed > 0.5 {
                events.push(Event::Wall {
                    kind: other.kind.as_str(),
                    speed,
                    point: p,
                });
            }
        }
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

fn whole_ball_inside(cell: i32, p: [f64; 3]) -> bool {
    let r = opening_rect(cell);
    p[0] > r.left + BALL_RADIUS
        && p[0] < r.right - BALL_RADIUS
        && p[1] > r.bottom + BALL_RADIUS
        && p[1] < r.top - BALL_RADIUS
}

fn hypot3(v: [f64; 3]) -> f64 {
    js_hypot3(v)
}

fn mul_quat(q: [f64; 4], dq: [f64; 4]) -> [f64; 4] {
    let (qx, qy, qz, qw) = (q[0], q[1], q[2], q[3]);
    let (dx, dy, dz, dw) = (dq[0], dq[1], dq[2], dq[3]);
    [
        qw * dx + qx * dw + qy * dz - qz * dy,
        qw * dy - qx * dz + qy * dw + qz * dx,
        qw * dz + qx * dy - qy * dx + qz * dw,
        qw * dw - qx * dx - qy * dy - qz * dz,
    ]
}

const CELLS_X_USIZE: usize = 5;
const CELLS_Y_USIZE: usize = 2;
const OPENING_F: f64 = aaronyuelin_world::OPENING;
const BAR_F: f64 = BAR;
const BAR_DEPTH: f64 = aaronyuelin_world::BAR_DEPTH;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_pose_is_the_f32_home_position() {
        let world = World::new();
        let pose = world.pose();
        assert!((pose[0]).abs() < 1e-12);
        assert!((pose[1] - (RESTING_Y as f32 as f64)).abs() < 1e-12);
        assert!((pose[2] - (RESTING_Z as f32 as f64)).abs() < 1e-12);
        assert!((pose[6] - 1.0).abs() < 1e-12);
        assert!(world.awake());
    }

    #[test]
    fn a_straight_shot_eventually_records_a_goal_or_a_bar() {
        let mut world = World::new();
        let aim = opening_rect(2);
        let vel = aaronyuelin_world::launch_from_aim(
            [RESTING_X, RESTING_Y, RESTING_Z],
            [aim.cx, aim.cy, 0.0],
            1.0,
            0.0,
        )
        .unwrap();
        world.launch(vel[0], vel[1], vel[2]);
        let mut saw = false;
        for _ in 0..600 {
            let events = world.step(H);
            if events
                .iter()
                .any(|e| matches!(e, Event::Goal { .. } | Event::Bar { .. }))
            {
                saw = true;
                break;
            }
            if !world.awake() {
                break;
            }
        }
        assert!(saw, "shot produced neither a goal nor a bar");
    }
}
