use macroquad::{file, prelude::*};
use uom::si::acceleration::meter_per_second_squared;
use uom::si::f32::Time;
use uom::si::{mass::kilogram, time::second};

use crate::equipment::{Assembly, DropOutcome, Equipment, SNAP_RADIUS, TABLE_TOP, THREAD_LEN};
use crate::field::Field;
use crate::pendulum::Pendulum;
use crate::resource::{ResourceError, Resources};
use crate::window::world_camera;

const NOTICE_SECONDS: f32 = 2.4;
const TRAY_HEIGHT: f32 = 116.0;
const CARD_W: f32 = 104.0;
const CARD_H: f32 = 88.0;
const CARD_GAP: f32 = 12.0;

struct Drag {
    equipment: Equipment,
    /// World-space snap anchor under the pointer.
    position: Vec2,
}

struct Notice {
    text: &'static str,
    remaining: f32,
}

pub(crate) struct Game {
    field: Field,
    assembly: Assembly,
    pendulum: Option<Pendulum>,
    resources: Resources,
    drag: Option<Drag>,
    notice: Option<Notice>,
    paused: bool,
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
            notice: None,
            paused: false,
        })
    }

    fn reset(&mut self) {
        self.assembly = Assembly::fresh();
        self.pendulum = None;
        self.drag = None;
        self.notice = None;
    }

    fn hand_offset(&self) -> Vec2 {
        self.resources.retort.get_snap("hand")
    }

    fn update_drag(&mut self) {
        let (mx, my) = mouse_position();
        let screen = vec2(mx, my);
        let world = world_camera().screen_to_world(screen);

        if is_mouse_button_pressed(MouseButton::Left) && self.drag.is_none() {
            if let Some(equipment) = equipment_at(screen) {
                if self.assembly.card_available(equipment) {
                    self.assembly.take_card(equipment);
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
                        if drag.equipment == Equipment::Bob {
                            self.pendulum = self.assembly.hand(hand_offset).map(Pendulum::new);
                        }
                    }
                }
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        if is_key_pressed(KeyCode::Space) {
            self.paused = !self.paused;
        }
        if is_key_pressed(KeyCode::R) {
            self.reset();
        }

        if let Some(notice) = &mut self.notice {
            notice.remaining -= dt;
            if notice.remaining <= 0.0 {
                self.notice = None;
            }
        }

        self.update_drag();

        if self.paused {
            return;
        }

        let gravity = self.field.acceleration.get::<meter_per_second_squared>();
        if let Some(retort) = &mut self.assembly.retort {
            retort.step(gravity, dt);
        }

        let hand = self.assembly.hand(self.hand_offset());
        if let (Some(pendulum), Some(hand)) = (&mut self.pendulum, hand) {
            pendulum.pivot = hand;
            pendulum.step_rk4(&self.field, Time::new::<second>(dt));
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
                let end = hand - vec2(0.0, THREAD_LEN);
                self.resources.string.draw_between(hand, end);
                self.resources.pivot.draw_at(hand, 1.0);
            }
        }

        if let Some(drag) = &self.drag {
            if let Some(target) = self.assembly.snap_target(drag.equipment, hand_offset) {
                let pulse = 0.5 + 0.5 * (get_time() as f32 * 5.0).sin();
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

            match drag.equipment {
                Equipment::Retort => self.resources.retort.draw_at(
                    drag.position - self.resources.retort.anchor(),
                    Color::new(1.0, 1.0, 1.0, 0.75),
                ),
                Equipment::Thread => self
                    .resources
                    .string
                    .draw_between(drag.position, drag.position - vec2(0.0, THREAD_LEN)),
                Equipment::Bob => self.resources.bob.draw_at(drag.position, 1.0),
            }
        }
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
            if !self.assembly.card_available(equipment) {
                continue;
            }
            let rect = rects[i];
            let hovered = self.drag.is_none() && hit(rect, pointer);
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

            let icon_center = vec2(rect.x + rect.w / 2.0, rect.y + 30.0);
            match equipment {
                Equipment::Retort => {
                    self.resources
                        .retort
                        .draw_fit(icon_center, vec2(38.0, 44.0), WHITE)
                }
                Equipment::Thread => self.resources.string.draw_icon(
                    icon_center - vec2(0.0, 20.0),
                    icon_center + vec2(0.0, 20.0),
                    4.0,
                ),
                Equipment::Bob => self.resources.bob.draw_icon(icon_center, 17.0),
            }

            let size = measure_text(equipment.label(), None, 16, 1.0);
            draw_text(
                equipment.label(),
                rect.x + (rect.w - size.width) / 2.0,
                rect.y + rect.h - 10.0,
                16.0,
                Color::from_rgba(221, 226, 232, 255),
            );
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

fn card_rects() -> [Rect; 3] {
    let total = 3.0 * CARD_W + 2.0 * CARD_GAP;
    let left = (screen_width() - total) / 2.0;
    let top = screen_height() - TRAY_HEIGHT + 14.0;
    std::array::from_fn(|i| Rect::new(left + i as f32 * (CARD_W + CARD_GAP), top, CARD_W, CARD_H))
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
