use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};

use macroquad::{file, prelude::*};
use uom::si::acceleration::meter_per_second_squared;
use uom::si::f32::Time;
use uom::si::{mass::kilogram, time::second};

use crate::equipment::{
    Assembly, DEFAULT_LENGTH, DropOutcome, Equipment, MAX_LENGTH, PLACE_STOPWATCH, SNAP_RADIUS,
    TABLE_TOP, VISUAL_LENGTH_SCALE, thread_dir,
};
use crate::field::Field;
use crate::pendulum::Pendulum;
use crate::resource::{ResourceError, Resources};
use crate::window::world_camera;

const NOTICE_SECONDS: f32 = 2.4;
const TRAY_HEIGHT: f32 = 186.0;
const CARD_W: f32 = 104.0;
const CARD_H: f32 = 76.0;
const CARD_GAP: f32 = 10.0;
const STOPWATCH_W: f32 = 184.0;
const STOPWATCH_H: f32 = 92.0;
const STOPWATCH_MARGIN: f32 = 12.0;
const PROTRACTOR_ARC_RADIUS: f32 = 0.85;
const PROTRACTOR_HANDLE_GAP: f32 = 0.2;
const RULER_BAR_OFFSET: f32 = 0.14;
const RULER_HANDLE_GAP: f32 = 0.2;
const RULER_HANDLE_RADIUS: f32 = 0.05;
const RULER_HANDLE_HIT_RADIUS: f32 = 0.32;
const RETORT_HANDLE_RADIUS: f32 = 0.13;
const RETORT_HANDLE_HIT_RADIUS: f32 = 0.3;

fn draw_diamond(
    pos: Vec2,
    radius: f32,
    thickness: f32,
    color: Color,
    fill: Option<Color>,
    rotation: Option<f32>,
) {
    if let Some(fill) = fill {
        draw_poly(pos.x, pos.y, 4, radius, rotation.unwrap_or_default(), fill);
    }
    draw_poly_lines(
        pos.x,
        pos.y,
        4,
        radius,
        rotation.unwrap_or_default(),
        thickness,
        color,
    );
}

fn ruler_handle_position(hand: Vec2, angle_deg: f32, length: f32) -> Vec2 {
    let dir = thread_dir(angle_deg);
    let perp = vec2(-dir.y, dir.x);
    hand + dir * (length * VISUAL_LENGTH_SCALE) + perp * (RULER_BAR_OFFSET + RULER_HANDLE_GAP)
}

fn protractor_handle_position(hand: Vec2, angle_deg: f32, distance: f32) -> Vec2 {
    hand + thread_dir(angle_deg) * distance
}

#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayState {
    Setup = 0,
    Stopped = 1,
    Running = 2,
}

static STATE: AtomicU32 = AtomicU32::new(PlayState::Setup as u32);
static SWING_COUNT: AtomicU32 = AtomicU32::new(0);
static LENGTH: AtomicU32 = AtomicU32::new(0);
static ANGLE_DEG: AtomicU32 = AtomicU32::new(0);
static ELAPSED: AtomicU32 = AtomicU32::new(0);
static REARM_REQUEST: AtomicBool = AtomicBool::new(false);
static COMPLETE_SETUP_REQUEST: AtomicBool = AtomicBool::new(false);
// -1 no request, 0 stop, 1 run.
static RUN_REQUEST: AtomicI32 = AtomicI32::new(-1);

fn measurement_tools_visible(state: PlayState) -> bool {
    state != PlayState::Running
}

fn crossing_boundary_visible(state: PlayState) -> bool {
    state == PlayState::Running
}

#[unsafe(no_mangle)]
pub extern "C" fn game_state() -> u32 {
    STATE.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub extern "C" fn game_swing_count() -> u32 {
    SWING_COUNT.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
pub extern "C" fn game_length() -> f32 {
    f32::from_bits(LENGTH.load(Ordering::Relaxed))
}

#[unsafe(no_mangle)]
pub extern "C" fn game_angle_deg() -> f32 {
    f32::from_bits(ANGLE_DEG.load(Ordering::Relaxed))
}

#[unsafe(no_mangle)]
pub extern "C" fn game_elapsed() -> f32 {
    f32::from_bits(ELAPSED.load(Ordering::Relaxed))
}

#[unsafe(no_mangle)]
pub extern "C" fn set_running(running: i32) {
    RUN_REQUEST.store(if running != 0 { 1 } else { 0 }, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "C" fn rearm_run() {
    REARM_REQUEST.store(true, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub extern "C" fn game_complete_setup() {
    COMPLETE_SETUP_REQUEST.store(true, Ordering::Relaxed);
}

struct Drag {
    equipment: Equipment,
    /// World-space snap anchor under the pointer.
    position: Vec2,
}

#[derive(Clone, Copy)]
enum Adjust {
    Length,
    Angle,
}

struct Notice {
    text: &'static str,
    remaining: f32,
}

#[derive(Default)]
struct SwingCounter {
    crossings: u32,
    last_side: Option<bool>,
    timer_started: bool,
}

impl SwingCounter {
    fn restart(&mut self, angle_deg: Option<f32>) {
        self.crossings = 0;
        self.last_side = angle_deg.map(|angle| angle > 0.0);
        self.timer_started = false;
    }

    fn observe(&mut self, angle_deg: f32) {
        if angle_deg == 0.0 {
            return;
        }
        let on_right = angle_deg > 0.0;
        if self.last_side.is_some_and(|previous| previous != on_right) {
            self.crossings += 1;
            self.timer_started = true;
        }
        self.last_side = Some(on_right);
    }

    fn timer_started(&self) -> bool {
        self.timer_started
    }

    fn count(&self) -> u32 {
        self.crossings.saturating_sub(1) / 2
    }
}

pub(crate) struct Game {
    field: Field,
    assembly: Assembly,
    pendulum: Option<Pendulum>,
    resources: Resources,
    drag: Option<Drag>,
    adjust: Option<Adjust>,
    retort_drag: Option<Vec2>,
    notice: Option<Notice>,
    elapsed: f32,
    state: PlayState,
    swings: SwingCounter,
}

impl Game {
    pub async fn init() -> Result<Self, ResourceError> {
        file::set_pc_assets_folder("assets");
        Ok(Self {
            field: Field::default(),
            assembly: Assembly::fresh(),
            pendulum: None,
            resources: Resources::load().await?,
            drag: None,
            adjust: None,
            retort_drag: None,
            notice: None,
            elapsed: 0.0,
            state: PlayState::Setup,
            swings: SwingCounter::default(),
        })
    }

    fn rearm(&mut self) {
        self.rebuild_pendulum();
        self.elapsed = 0.0;
        self.drag = None;
        self.adjust = None;
        self.retort_drag = None;
        self.notice = None;
        self.state = if self.pendulum.is_some() {
            PlayState::Stopped
        } else {
            PlayState::Setup
        };
    }

    fn complete_setup(&mut self) {
        let hand_offset = self.hand_offset();
        self.assembly.complete_setup(0.0, hand_offset);
        self.swings = SwingCounter::default();
        self.rearm();
    }

    fn reset(&mut self) {
        self.assembly = Assembly::fresh();
        self.pendulum = None;
        self.drag = None;
        self.adjust = None;
        self.retort_drag = None;
        self.notice = None;
        self.elapsed = 0.0;
        self.state = PlayState::Setup;
        self.swings = SwingCounter::default();
    }

    fn hand_offset(&self) -> Vec2 {
        self.resources.retort.get_snap("hand")
    }

    fn retort_handle(&self) -> Option<Vec2> {
        let retort = self.assembly.retort?;
        let offset = self.resources.retort.reposition_handle()?;
        Some(retort.base + offset)
    }

    fn move_retort(&mut self, pointer: Vec2, grab: Vec2) {
        let Some(handle_offset) = self.resources.retort.reposition_handle() else {
            return;
        };
        let x = pointer.x - grab.x - handle_offset.x;
        if let Some(retort) = &mut self.assembly.retort {
            retort.slide_to(x);
        }
        let hand = self.assembly.hand(self.hand_offset());
        if let (Some(pendulum), Some(hand)) = (&mut self.pendulum, hand) {
            pendulum.pivot = hand;
        }
    }

    /// Keeps the protractor's default look at `DEFAULT_LENGTH`; scales with thread length.
    fn protractor_scale(&self) -> f32 {
        self.assembly.length / DEFAULT_LENGTH
    }

    fn protractor_handle_distance(&self) -> f32 {
        PROTRACTOR_ARC_RADIUS * self.protractor_scale() + PROTRACTOR_HANDLE_GAP
    }

    fn protractor_handle(&self, hand: Vec2) -> Vec2 {
        protractor_handle_position(
            hand,
            self.assembly.angle_deg,
            self.protractor_handle_distance(),
        )
    }

    fn ruler_handle(&self, hand: Vec2) -> Vec2 {
        ruler_handle_position(hand, self.assembly.angle_deg, self.assembly.length)
    }

    fn rebuild_pendulum(&mut self) {
        self.pendulum = if self.assembly.bob_attached {
            self.assembly
                .hand(self.hand_offset())
                .map(|hand| {
                    Pendulum::new_airborne(hand, self.assembly.length, self.assembly.angle_deg)
                })
        } else {
            None
        };
        self.swings
            .restart(self.pendulum.as_ref().map(Pendulum::angle_deg));
    }

    fn apply_adjust(&mut self, adjust: Adjust, world: Vec2) {
        let Some(hand) = self.assembly.hand(self.hand_offset()) else {
            return;
        };
        let changed = match adjust {
            Adjust::Length => {
                let dir = thread_dir(self.assembly.angle_deg);
                self.assembly
                    .set_length((world - hand).dot(dir) / VISUAL_LENGTH_SCALE)
            }
            Adjust::Angle => {
                let dx = world.x - hand.x;
                let dy = world.y - hand.y;
                self.assembly.set_angle(dx.atan2(-dy).to_degrees())
            }
        };
        if changed {
            self.rebuild_pendulum();
            self.elapsed = 0.0;
        }
    }

    fn adjust_hit(&self, world: Vec2) -> Option<Adjust> {
        if !measurement_tools_visible(self.state) {
            return None;
        }
        let hand = self.assembly.hand(self.hand_offset())?;
        let mut best: Option<(f32, Adjust)> = None;

        if self.assembly.ruler_attached {
            let handle = self.ruler_handle(hand);
            let distance = world.distance(handle);
            if distance <= RULER_HANDLE_HIT_RADIUS {
                best = Some((distance, Adjust::Length));
            }
        }

        if self.assembly.protractor_attached {
            let handle = self.protractor_handle(hand);
            let distance = world.distance(handle);
            let hit_radius = RULER_HANDLE_HIT_RADIUS;
            if distance <= hit_radius && best.map_or(true, |(best_d, _)| distance < best_d) {
                best = Some((distance, Adjust::Angle));
            }
        }

        best.map(|(_, adjust)| adjust)
    }

    fn update_interactions(&mut self) {
        let (mx, my) = mouse_position();
        let screen = vec2(mx, my);
        let world = world_camera().screen_to_world(screen);

        if !measurement_tools_visible(self.state) {
            self.adjust = None;
            self.retort_drag = None;
            let hide_drag = self.drag.as_ref().is_some_and(|drag| {
                matches!(drag.equipment, Equipment::Ruler | Equipment::Protractor)
            });
            if hide_drag {
                if let Some(drag) = self.drag.take() {
                    self.assembly.return_card(drag.equipment);
                }
            }
        }

        if let Some(grab) = self.retort_drag {
            if is_mouse_button_down(MouseButton::Left) {
                self.move_retort(world, grab);
            } else {
                self.retort_drag = None;
            }
            return;
        }

        if let Some(adjust) = self.adjust {
            if is_mouse_button_down(MouseButton::Left) {
                self.apply_adjust(adjust, world);
            } else {
                self.adjust = None;
            }
            return;
        }

        if is_mouse_button_pressed(MouseButton::Left) && self.drag.is_none() {
            if let Some(handle) = self.retort_handle() {
                if world.distance(handle) <= RETORT_HANDLE_HIT_RADIUS {
                    let grab = world - handle;
                    self.retort_drag = Some(grab);
                    self.move_retort(world, grab);
                    return;
                }
            }

            if let Some(adjust) = self.adjust_hit(world) {
                self.adjust = Some(adjust);
                self.apply_adjust(adjust, world);
                return;
            }

            if let Some(equipment) = equipment_at(screen) {
                let hidden_tool = !measurement_tools_visible(self.state)
                    && matches!(equipment, Equipment::Ruler | Equipment::Protractor);
                if !hidden_tool && self.assembly.card_available(equipment) {
                    self.assembly.take_card(equipment);
                    if matches!(equipment, Equipment::Ruler | Equipment::Protractor)
                        && self.pendulum.is_some()
                    {
                        self.rebuild_pendulum();
                        self.elapsed = 0.0;
                    }
                    self.drag = Some(Drag {
                        equipment,
                        position: world,
                    });
                }
            }
        }

        if let Some(drag) = &mut self.drag {
            drag.position = world;
        }

        if is_mouse_button_released(MouseButton::Left) {
            if let Some(drag) = self.drag.take() {
                if screen.y >= screen_height() - TRAY_HEIGHT {
                    self.assembly.return_card(drag.equipment);
                    return;
                }

                if drag.equipment == Equipment::Stopwatch {
                    if hit(stopwatch_zone(), screen) {
                        self.assembly.stopwatch_placed = true;
                        self.notice = None;
                    } else {
                        self.assembly.return_card(drag.equipment);
                        self.notice = Some(Notice {
                            text: PLACE_STOPWATCH,
                            remaining: NOTICE_SECONDS,
                        });
                    }
                    return;
                }

                let hand_offset = self.hand_offset();
                let retort_anchor = self.resources.retort.anchor();
                let outcome = self.assembly.resolve_drop(
                    drag.equipment,
                    drag.position,
                    hand_offset,
                    retort_anchor,
                );

                match outcome {
                    DropOutcome::Returned(text) => {
                        self.assembly.return_card(drag.equipment);
                        self.notice = Some(Notice {
                            text,
                            remaining: NOTICE_SECONDS,
                        });
                    }
                    DropOutcome::Placed => {
                        self.notice = None;
                        if matches!(
                            drag.equipment,
                            Equipment::Bob | Equipment::Ruler | Equipment::Protractor
                        ) {
                            self.rebuild_pendulum();
                            self.elapsed = 0.0;
                        }
                    }
                }
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        if is_key_pressed(KeyCode::R) {
            self.reset();
        }

        if REARM_REQUEST.swap(false, Ordering::Relaxed) {
            RUN_REQUEST.store(-1, Ordering::Relaxed);
            self.rearm();
        }

        if COMPLETE_SETUP_REQUEST.swap(false, Ordering::Relaxed) {
            RUN_REQUEST.store(-1, Ordering::Relaxed);
            self.complete_setup();
        }

        if self.state == PlayState::Setup {
            RUN_REQUEST.store(-1, Ordering::Relaxed);
        } else {
            if is_key_pressed(KeyCode::Space) {
                self.state = match self.state {
                    PlayState::Running => PlayState::Stopped,
                    PlayState::Stopped => PlayState::Running,
                    PlayState::Setup => PlayState::Setup,
                };
            }
            match RUN_REQUEST.swap(-1, Ordering::Relaxed) {
                0 => self.state = PlayState::Stopped,
                1 => self.state = PlayState::Running,
                _ => {}
            }
        }

        if let Some(notice) = &mut self.notice {
            notice.remaining -= dt;
            if notice.remaining <= 0.0 {
                self.notice = None;
            }
        }

        // Setup and adjustments stay interactive in every play state.
        self.update_interactions();
        if self.state == PlayState::Setup && self.pendulum.is_some() {
            self.state = PlayState::Stopped;
        }

        let gravity = self.field.acceleration.get::<meter_per_second_squared>();
        if let Some(retort) = &mut self.assembly.retort {
            retort.step(gravity, dt);
        }

        let hand = self.assembly.hand(self.hand_offset());
        if let (Some(pendulum), Some(hand)) = (&mut self.pendulum, hand) {
            pendulum.pivot = hand;
        }

        if self.state == PlayState::Running {
            if let Some(pendulum) = &mut self.pendulum {
                pendulum.step_rk4(&self.field, Time::new::<second>(dt));
            }
            if let Some(pendulum) = &self.pendulum {
                let timer_was_started = self.swings.timer_started();
                self.swings.observe(pendulum.angle_deg());
                if timer_was_started {
                    self.elapsed += dt;
                }
            }
        }

        STATE.store(self.state as u32, Ordering::Relaxed);
        SWING_COUNT.store(self.swings.count(), Ordering::Relaxed);
        LENGTH.store(self.assembly.length.to_bits(), Ordering::Relaxed);
        ANGLE_DEG.store(self.assembly.angle_deg.to_bits(), Ordering::Relaxed);
        ELAPSED.store(self.elapsed.to_bits(), Ordering::Relaxed);
    }

    fn draw_crossing_boundary(&self, pivot: Vec2) {
        let color = Color::new(0.45, 0.8, 1.0, 0.65);
        let bottom = pivot.y - MAX_LENGTH * VISUAL_LENGTH_SCALE - 0.25;
        let mut y = pivot.y;
        while y > bottom {
            let next = (y - 0.12).max(bottom);
            draw_line(pivot.x, y, pivot.x, next, 0.025, color);
            y -= 0.2;
        }
    }

    fn draw_ruler(&self, hand: Vec2) {
        let angle_deg = self.assembly.angle_deg;
        let dir = thread_dir(angle_deg);
        let perp = vec2(-dir.y, dir.x);
        let offset = perp * RULER_BAR_OFFSET;
        let color = Color::new(0.95, 0.82, 0.55, 0.95);

        let start = hand + offset;
        let end = hand + dir * MAX_LENGTH * VISUAL_LENGTH_SCALE + offset;
        draw_line(start.x, start.y, end.x, end.y, 0.025, color);

        for i in 0..=10 {
            let base = hand + dir * (i as f32 * 0.1 * VISUAL_LENGTH_SCALE) + offset;
            let tick = if i % 5 == 0 { 0.09 } else { 0.05 };
            draw_line(
                base.x,
                base.y,
                base.x + perp.x * tick,
                base.y + perp.y * tick,
                0.015,
                color,
            );
        }

        let handle = self.ruler_handle(hand);
        draw_diamond(
            handle,
            RULER_HANDLE_RADIUS,
            0.025,
            Color::new(1.0, 0.82, 0.31, 1.0),
            Some(Color::new(1.0, 0.82, 0.31, 0.14)),
            Some(angle_deg),
        );
    }

    fn draw_protractor(&self, hand: Vec2) {
        let color = Color::new(0.45, 0.8, 1.0, 0.95);
        let angle = self.assembly.angle_deg;
        let scale = self.protractor_scale();
        let handle_distance = self.protractor_handle_distance();

        draw_line(
            hand.x,
            hand.y,
            hand.x,
            hand.y - handle_distance,
            0.015,
            Color::new(0.45, 0.8, 1.0, 0.35),
        );
        draw_arc(
            hand.x,
            hand.y,
            40,
            PROTRACTOR_ARC_RADIUS * scale,
            -90.0,
            0.025,
            angle,
            color,
        );

        for k in 0..=9 {
            let radians = (-90.0 + k as f32 * 10.0).to_radians();
            let dir = vec2(radians.cos(), radians.sin());
            let inner = hand + dir * 0.85 * scale;
            let outer = hand + dir * if k % 3 == 0 { 0.95 } else { 0.91 } * scale;
            draw_line(inner.x, inner.y, outer.x, outer.y, 0.015, color);
        }

        let handle = self.protractor_handle(hand);
        draw_diamond(
            handle,
            RULER_HANDLE_RADIUS,
            0.025,
            Color::new(1.0, 0.82, 0.31, 1.0),
            None,
            Some(angle),
        );
    }

    fn draw_snap_ring(&self, target: Vec2, pulse: f32) {
        draw_circle(
            target.x,
            target.y,
            SNAP_RADIUS,
            Color::new(1.0, 0.82, 0.31, 0.10 + 0.12 * pulse),
        );
        draw_circle_lines(
            target.x,
            target.y,
            SNAP_RADIUS,
            0.04,
            Color::new(1.0, 0.82, 0.31, 0.65 + 0.35 * pulse),
        );
    }

    fn draw_drag_ghost(&self, drag: &Drag) {
        match drag.equipment {
            Equipment::Retort => self.resources.retort.draw_at(
                drag.position - self.resources.retort.anchor(),
                Color::new(1.0, 1.0, 1.0, 0.75),
            ),
            Equipment::Thread => {
                let end = drag.position
                    + thread_dir(self.assembly.angle_deg)
                        * self.assembly.length
                        * VISUAL_LENGTH_SCALE;
                self.resources.string.draw_between(drag.position, end);
            }
            Equipment::Bob => self.resources.bob.draw_at(drag.position, 1.0),
            Equipment::Ruler => {
                let color = Color::new(0.95, 0.82, 0.55, 0.9);
                let left = drag.position - vec2(0.35, 0.0);
                let right = drag.position + vec2(0.35, 0.0);
                draw_line(left.x, left.y, right.x, right.y, 0.05, color);
                for i in 0..=7 {
                    let x = left.x + i as f32 * 0.1;
                    let tick = if i % 4 == 0 { 0.12 } else { 0.07 };
                    draw_line(x, drag.position.y, x, drag.position.y + tick, 0.02, color);
                }
            }
            Equipment::Protractor => {
                let color = Color::new(0.45, 0.8, 1.0, 0.9);
                draw_arc(
                    drag.position.x,
                    drag.position.y,
                    24,
                    0.35,
                    0.0,
                    0.03,
                    180.0,
                    color,
                );
                draw_line(
                    drag.position.x,
                    drag.position.y,
                    drag.position.x + 0.35,
                    drag.position.y,
                    0.025,
                    color,
                );
            }
            Equipment::Stopwatch => {}
        }
    }

    pub fn draw_world(&self) {
        let camera = world_camera();
        let corner_a = camera.screen_to_world(vec2(0.0, 0.0));
        let corner_b = camera.screen_to_world(vec2(screen_width(), screen_height()));
        let left = corner_a.x.min(corner_b.x);
        let right = corner_a.x.max(corner_b.x);
        let bottom = corner_a.y.min(corner_b.y);

        draw_rectangle(
            left,
            bottom,
            right - left,
            TABLE_TOP - bottom,
            Color::from_rgba(92, 64, 51, 255),
        );
        draw_line(
            left,
            TABLE_TOP,
            right,
            TABLE_TOP,
            0.04,
            Color::from_rgba(130, 94, 74, 255),
        );

        if let Some(retort) = self.assembly.retort {
            self.resources.retort.draw_at(retort.base, WHITE);
        }

        if measurement_tools_visible(self.state) {
            if let Some(handle) = self.retort_handle() {
                draw_diamond(
                    handle,
                    RETORT_HANDLE_RADIUS,
                    0.03,
                    Color::new(1.0, 0.82, 0.31, 1.0),
                    Some(Color::new(1.0, 0.82, 0.31, 0.12)),
                    None,
                );
            }
        }

        if crossing_boundary_visible(self.state) {
            if let Some(pendulum) = &self.pendulum {
                self.draw_crossing_boundary(pendulum.pivot);
            }
        }

        let hand_offset = self.hand_offset();
        if let Some(pendulum) = &self.pendulum {
            let bob = pendulum.bob_position();
            let pivot = pendulum.pivot;
            let mass_scale = pendulum.mass.get::<kilogram>().sqrt();

            self.resources.string.draw_between(pivot, bob);
            self.resources.pivot.draw_at(pivot, 1.0);
            self.resources.bob.draw_at(bob, mass_scale);
        } else if self.assembly.thread_attached {
            if let Some(hand) = self.assembly.hand(hand_offset) {
                let end = hand
                    + thread_dir(self.assembly.angle_deg)
                        * self.assembly.length
                        * VISUAL_LENGTH_SCALE;
                self.resources.string.draw_between(hand, end);
                self.resources.pivot.draw_at(hand, 1.0);
            }
        }

        if measurement_tools_visible(self.state) {
            if let Some(hand) = self.assembly.hand(hand_offset) {
                if self.assembly.ruler_attached {
                    self.draw_ruler(hand);
                }
                if self.assembly.protractor_attached {
                    self.draw_protractor(hand);
                }
            }
        }

        if let Some(drag) = &self.drag {
            let pulse = 0.5 + 0.5 * (get_time() as f32 * 5.0).sin();
            if drag.equipment == Equipment::Ruler {
                if let (Some(hand), Some(end)) = (
                    self.assembly.hand(hand_offset),
                    self.assembly.thread_end(hand_offset),
                ) {
                    draw_line(
                        hand.x,
                        hand.y,
                        end.x,
                        end.y,
                        SNAP_RADIUS * 2.0,
                        Color::new(1.0, 0.82, 0.31, 0.10 + 0.10 * pulse),
                    );
                    draw_line(
                        hand.x,
                        hand.y,
                        end.x,
                        end.y,
                        0.04,
                        Color::new(1.0, 0.82, 0.31, 0.65 + 0.35 * pulse),
                    );
                }
            } else if let Some(target) = self.assembly.snap_target(drag.equipment, hand_offset) {
                self.draw_snap_ring(target, pulse);
            }

            self.draw_drag_ghost(drag);
        }
    }

    fn draw_world_label(&self, text: &str, world_pos: Vec2, font_size: u16) {
        let screen = world_camera().world_to_screen(world_pos);
        let size = measure_text(text, None, font_size, 1.0);
        let x = screen.x - size.width / 2.0;
        let y = screen.y;

        draw_rectangle(
            x - 6.0,
            y - size.height - 2.0,
            size.width + 12.0,
            size.height + 6.0,
            Color::from_rgba(20, 24, 30, 220),
        );
        draw_text(text, x, y, font_size as f32, WHITE);
    }

    fn draw_card(&self, rect: Rect, equipment: Equipment, hovered: bool) {
        draw_rectangle(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            if hovered {
                Color::from_rgba(38, 45, 56, 255)
            } else {
                Color::from_rgba(28, 33, 41, 255)
            },
        );
        draw_rectangle_lines(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            1.5,
            if hovered {
                Color::from_rgba(255, 209, 79, 255)
            } else {
                Color::from_rgba(70, 78, 90, 255)
            },
        );

        let icon_center = vec2(rect.x + rect.w / 2.0, rect.y + 25.0);
        let ink = Color::from_rgba(221, 226, 232, 255);
        match equipment {
            Equipment::Retort => {
                self.resources
                    .retort
                    .draw_fit(icon_center, vec2(32.0, 36.0), WHITE);
            }
            Equipment::Thread => self.resources.string.draw_icon(
                icon_center - vec2(0.0, 16.0),
                icon_center + vec2(0.0, 16.0),
                4.0,
            ),
            Equipment::Bob => self.resources.bob.draw_icon(icon_center, 14.0),
            Equipment::Stopwatch => {
                draw_circle_lines(icon_center.x, icon_center.y + 2.0, 13.0, 2.0, ink);
                draw_line(
                    icon_center.x,
                    icon_center.y + 2.0,
                    icon_center.x,
                    icon_center.y - 6.0,
                    2.0,
                    ink,
                );
                draw_line(
                    icon_center.x,
                    icon_center.y + 2.0,
                    icon_center.x + 6.0,
                    icon_center.y + 5.0,
                    2.0,
                    ink,
                );
                draw_line(
                    icon_center.x - 4.0,
                    icon_center.y - 14.0,
                    icon_center.x + 4.0,
                    icon_center.y - 14.0,
                    2.5,
                    ink,
                );
            }
            Equipment::Ruler => {
                let r = Rect::new(icon_center.x - 18.0, icon_center.y - 7.0, 36.0, 14.0);
                draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, ink);
                for i in 0..=6 {
                    let x = r.x + 4.0 + i as f32 * 28.0 / 6.0;
                    let tick = if i % 3 == 0 { 7.0 } else { 4.0 };
                    draw_line(x, r.y, x, r.y + tick, 1.5, ink);
                }
            }
            Equipment::Protractor => {
                draw_arc(
                    icon_center.x,
                    icon_center.y + 7.0,
                    20,
                    15.0,
                    180.0,
                    2.0,
                    180.0,
                    ink,
                );
                draw_line(
                    icon_center.x - 15.0,
                    icon_center.y + 7.0,
                    icon_center.x + 15.0,
                    icon_center.y + 7.0,
                    2.0,
                    ink,
                );
            }
        }

        let size = measure_text(equipment.label(), None, 15, 1.0);
        draw_text(
            equipment.label(),
            rect.x + (rect.w - size.width) / 2.0,
            rect.y + rect.h - 8.0,
            15.0,
            Color::from_rgba(221, 226, 232, 255),
        );
    }

    pub fn draw_screen_ui(&self) {
        draw_text("Pause (Space) | Reset (R)", 16.0, 28.0, 22.0, WHITE);

        let tray_top = screen_height() - TRAY_HEIGHT;
        draw_rectangle(
            0.0,
            tray_top,
            screen_width(),
            TRAY_HEIGHT,
            Color::from_rgba(13, 16, 21, 240),
        );
        draw_line(
            0.0,
            tray_top,
            screen_width(),
            tray_top,
            1.0,
            Color::from_rgba(70, 78, 90, 255),
        );

        let pointer = vec2(mouse_position().0, mouse_position().1);
        let rects = card_rects();
        for (i, equipment) in Equipment::ALL.into_iter().enumerate() {
            let hidden_tool = !measurement_tools_visible(self.state)
                && matches!(equipment, Equipment::Ruler | Equipment::Protractor);
            if hidden_tool || !self.assembly.card_available(equipment) {
                continue;
            }
            let hovered = self.drag.is_none() && self.adjust.is_none() && hit(rects[i], pointer);
            self.draw_card(rects[i], equipment, hovered);
        }

        let zone = stopwatch_zone();
        if let Some(drag) = &self.drag {
            if drag.equipment == Equipment::Stopwatch {
                let pulse = 0.5 + 0.5 * (get_time() as f32 * 5.0).sin();
                draw_rectangle(
                    zone.x,
                    zone.y,
                    zone.w,
                    zone.h,
                    Color::new(1.0, 0.82, 0.31, 0.10 + 0.10 * pulse),
                );
                draw_rectangle_lines(
                    zone.x,
                    zone.y,
                    zone.w,
                    zone.h,
                    2.0,
                    Color::new(1.0, 0.82, 0.31, 0.65 + 0.35 * pulse),
                );

                let c = vec2(pointer.x, pointer.y);
                draw_circle_lines(c.x, c.y, 22.0, 2.5, WHITE);
                draw_line(c.x, c.y, c.x, c.y - 12.0, 2.5, WHITE);
                draw_line(c.x, c.y, c.x + 10.0, c.y + 6.0, 2.5, WHITE);
            }
        }

        if self.assembly.stopwatch_placed {
            draw_rectangle(
                zone.x,
                zone.y,
                zone.w,
                zone.h,
                Color::from_rgba(20, 24, 30, 235),
            );
            draw_rectangle_lines(
                zone.x,
                zone.y,
                zone.w,
                zone.h,
                1.5,
                Color::from_rgba(70, 78, 90, 255),
            );
            let c = vec2(zone.x + 32.0, zone.y + 44.0);
            draw_circle_lines(c.x, c.y, 18.0, 2.5, WHITE);
            draw_line(c.x, c.y, c.x, c.y - 10.0, 2.5, WHITE);
            draw_line(c.x, c.y, c.x + 8.0, c.y + 5.0, 2.5, WHITE);
            draw_text(
                "Stopwatch",
                zone.x + 60.0,
                zone.y + 20.0,
                14.0,
                Color::from_rgba(160, 170, 184, 255),
            );
            draw_text(
                &format!("{:.2} s", self.elapsed),
                zone.x + 60.0,
                zone.y + 46.0,
                22.0,
                WHITE,
            );
            draw_text(
                &format!("Count: {}", self.swings.count()),
                zone.x + 60.0,
                zone.y + 72.0,
                16.0,
                WHITE,
            );
        }

        if measurement_tools_visible(self.state) {
            if let Some(hand) = self.assembly.hand(self.hand_offset()) {
                if self.assembly.ruler_attached {
                    let dir = thread_dir(self.assembly.angle_deg);
                    let perp = vec2(-dir.y, dir.x);
                    let label_pos = hand
                        + dir * (self.assembly.length * 0.5 * VISUAL_LENGTH_SCALE)
                        + perp * 0.42;
                    self.draw_world_label(&format!("{:.2} m", self.assembly.length), label_pos, 18);
                }
                if self.assembly.protractor_attached {
                    let angle = self.assembly.angle_deg;
                    let mid_dir = thread_dir(angle * 0.5);
                    let label_pos = hand + mid_dir * 1.15 * self.protractor_scale();
                    self.draw_world_label(&format!("{:.0}°", angle), label_pos, 18);
                }
            }
        }

        if let Some(notice) = &self.notice {
            let size = measure_text(notice.text, None, 20, 1.0);
            let width = size.width + 24.0;
            let x = ((screen_width() - width) / 2.0).max(4.0);
            let y = tray_top - 48.0;

            draw_rectangle(x, y, width, 38.0, Color::from_rgba(20, 24, 30, 235));
            draw_text(notice.text, x + 12.0, y + 26.0, 20.0, WHITE);
        }
    }
}

fn card_rects() -> [Rect; 6] {
    let total = 3.0 * CARD_W + 2.0 * CARD_GAP;
    let left = (screen_width() - total) / 2.0;
    let top = screen_height() - TRAY_HEIGHT + 12.0;
    std::array::from_fn(|i| {
        let row = i / 3;
        let col = i % 3;
        Rect::new(
            left + col as f32 * (CARD_W + CARD_GAP),
            top + row as f32 * (CARD_H + CARD_GAP),
            CARD_W,
            CARD_H,
        )
    })
}

fn stopwatch_zone() -> Rect {
    let tray_top = screen_height() - TRAY_HEIGHT;
    Rect::new(
        STOPWATCH_MARGIN,
        tray_top - STOPWATCH_MARGIN - STOPWATCH_H,
        STOPWATCH_W,
        STOPWATCH_H,
    )
}

fn hit(rect: Rect, point: Vec2) -> bool {
    point.x >= rect.x
        && point.x <= rect.x + rect.w
        && point.y >= rect.y
        && point.y <= rect.y + rect.h
}

fn equipment_at(pointer: Vec2) -> Option<Equipment> {
    let rects = card_rects();
    Equipment::ALL
        .into_iter()
        .enumerate()
        .find(|(i, _)| hit(rects[*i], pointer))
        .map(|(_, equipment)| equipment)
}

#[cfg(test)]
mod tests {
    use super::{
        PlayState, RULER_BAR_OFFSET, RULER_HANDLE_GAP, SwingCounter, crossing_boundary_visible,
        measurement_tools_visible, protractor_handle_position, ruler_handle_position,
    };
    use crate::equipment::{VISUAL_LENGTH_SCALE, thread_dir};
    use macroquad::math::vec2;

    #[test]
    fn ruler_handle_sits_above_the_bar_with_a_gap() {
        let hand = vec2(1.0, 2.0);
        let angle = 30.0;
        let length = 0.5;
        let dir = thread_dir(angle);
        let perp = vec2(-dir.y, dir.x);
        let handle = ruler_handle_position(hand, angle, length);
        let expected = hand
            + dir * (length * VISUAL_LENGTH_SCALE)
            + perp * (RULER_BAR_OFFSET + RULER_HANDLE_GAP);
        assert!((handle - expected).length() < 1e-5);
        let projected = (handle - hand).dot(dir) / VISUAL_LENGTH_SCALE;
        assert!((projected - length).abs() < 1e-5);
    }

    #[test]
    fn protractor_handle_sits_beyond_the_arc() {
        let hand = vec2(1.0, 2.0);
        let angle = 30.0;
        let distance = 1.25;
        let handle = protractor_handle_position(hand, angle, distance);
        assert!(((handle - hand).length() - distance).abs() < 1e-5);
    }

    #[test]
    fn measurement_tools_hide_only_while_running() {
        assert!(measurement_tools_visible(PlayState::Setup));
        assert!(measurement_tools_visible(PlayState::Stopped));
        assert!(!measurement_tools_visible(PlayState::Running));
    }

    #[test]
    fn crossing_boundary_shows_only_while_running() {
        assert!(!crossing_boundary_visible(PlayState::Setup));
        assert!(!crossing_boundary_visible(PlayState::Stopped));
        assert!(crossing_boundary_visible(PlayState::Running));
    }

    #[test]
    fn swing_count_increments_after_first_full_crossing() {
        let mut counter = SwingCounter::default();
        counter.restart(Some(30.0));
        assert!(!counter.timer_started());
        let mut counts = Vec::new();
        for angle in [-3.0, 3.0, -3.0, 3.0, -3.0, 3.0] {
            counter.observe(angle);
            counts.push(counter.count());
        }
        assert!(counter.timer_started());
        assert_eq!(counts, [0, 0, 1, 1, 2, 2]);
    }

    #[test]
    fn restart_resets_count_and_baseline_side() {
        let mut counter = SwingCounter::default();
        counter.restart(Some(-10.0));
        counter.observe(10.0);
        counter.observe(-10.0);
        counter.observe(10.0);
        assert_eq!(counter.count(), 1);
        counter.restart(Some(-10.0));
        assert_eq!(counter.count(), 0);
        counter.observe(-5.0);
        assert_eq!(counter.count(), 0);
    }
}
