use macroquad::math::{Vec2, vec2};

pub(crate) const TABLE_TOP: f32 = 0.0;
pub(crate) const SNAP_RADIUS: f32 = 0.55;
pub(crate) const MIN_LENGTH: f32 = 0.1;
pub(crate) const MAX_LENGTH: f32 = 1.0;
pub(crate) const DEFAULT_LENGTH: f32 = 0.5;
pub(crate) const MIN_ANGLE: f32 = 1.0;
pub(crate) const MAX_ANGLE: f32 = 90.0;
pub(crate) const DEFAULT_ANGLE: f32 = 30.0;
/// World-space drawing scale for the thread; physics keeps the meter length.
pub(crate) const VISUAL_LENGTH_SCALE: f32 = 1.5;

pub(crate) const NEED_RETORT: &str = "Please place retort stand first";
pub(crate) const PLACE_THREAD: &str = "Please place thread on the retort stand";
pub(crate) const NEED_THREAD: &str = "Please place thread first";
pub(crate) const PLACE_BOB: &str = "Please place bob on the thread";
pub(crate) const PLACE_RULER: &str = "Please place ruler on the thread";
pub(crate) const PLACE_PROTRACTOR: &str = "Please place protractor on the pivot";
pub(crate) const PLACE_STOPWATCH: &str = "Please place stopwatch at bottom left";

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Equipment {
    Retort = 0,
    Thread = 1,
    Bob = 2,
    Stopwatch = 3,
    Ruler = 4,
    Protractor = 5,
}

impl Equipment {
    pub const ALL: [Self; 6] = [
        Self::Retort,
        Self::Thread,
        Self::Bob,
        Self::Stopwatch,
        Self::Ruler,
        Self::Protractor,
    ];

    fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Equipment::Retort => "Retort stand",
            Equipment::Thread => "Thread",
            Equipment::Bob => "Bob",
            Equipment::Stopwatch => "Stopwatch",
            Equipment::Ruler => "Ruler",
            Equipment::Protractor => "Protractor",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropOutcome {
    Placed,
    Returned(&'static str),
}

#[derive(Clone, Copy)]
pub(crate) struct RetortBody {
    /// Offset from the manifest position; base centre rests at `base.y`.
    pub base: Vec2,
    pub velocity_y: f32,
}

impl RetortBody {
    pub fn hand(self, hand_offset: Vec2) -> Vec2 {
        self.base + hand_offset
    }

    pub fn step(&mut self, gravity: f32, dt: f32) {
        self.velocity_y -= gravity * dt;
        self.base.y += self.velocity_y * dt;
        if self.base.y <= TABLE_TOP {
            self.base.y = TABLE_TOP;
            self.velocity_y = 0.0;
        }
    }

    pub fn slide_to(&mut self, x: f32) {
        self.base = vec2(x, TABLE_TOP);
        self.velocity_y = 0.0;
    }
}

/// Unit vector from the pivot along the thread at `angle_deg` from vertical.
pub(crate) fn thread_dir(angle_deg: f32) -> Vec2 {
    let radians = angle_deg.to_radians();
    vec2(radians.sin(), -radians.cos())
}

pub(crate) fn distance_to_segment(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= f32::EPSILON {
        return point.distance(a);
    }
    let t = ((point - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    point.distance(a + ab * t)
}

#[derive(Default)]
pub(crate) struct Assembly {
    cards: [bool; 6],
    pub retort: Option<RetortBody>,
    pub thread_attached: bool,
    pub bob_attached: bool,
    pub stopwatch_placed: bool,
    pub ruler_attached: bool,
    pub protractor_attached: bool,
    pub length: f32,
    pub angle_deg: f32,
}

impl Assembly {
    pub fn fresh() -> Self {
        Self {
            cards: [true; 6],
            length: DEFAULT_LENGTH,
            angle_deg: DEFAULT_ANGLE,
            ..Default::default()
        }
    }

    /// Debug shortcut: place every piece of equipment with the hand at `hand_x`.
    pub fn complete_setup(&mut self, hand_x: f32, hand_offset: Vec2) {
        *self = Self::fresh();
        self.retort = Some(RetortBody {
            base: vec2(hand_x - hand_offset.x, TABLE_TOP),
            velocity_y: 0.0,
        });
        self.thread_attached = true;
        self.bob_attached = true;
        self.stopwatch_placed = true;
        self.ruler_attached = true;
        self.protractor_attached = true;
        self.cards = [false; 6];
    }

    pub fn card_available(&self, equipment: Equipment) -> bool {
        self.cards[equipment.index()]
    }

    pub fn take_card(&mut self, equipment: Equipment) {
        self.cards[equipment.index()] = false;
    }

    pub fn return_card(&mut self, equipment: Equipment) {
        self.cards[equipment.index()] = true;
    }

    pub fn hand(&self, hand_offset: Vec2) -> Option<Vec2> {
        self.retort.map(|retort| retort.hand(hand_offset))
    }

    pub fn thread_end(&self, hand_offset: Vec2) -> Option<Vec2> {
        if !self.thread_attached {
            return None;
        }
        self.hand(hand_offset)
            .map(|hand| hand + thread_dir(self.angle_deg) * self.length * VISUAL_LENGTH_SCALE)
    }

    /// Highlight and snap logic share this point and `SNAP_RADIUS`.
    pub fn snap_target(&self, equipment: Equipment, hand_offset: Vec2) -> Option<Vec2> {
        let hand = self.hand(hand_offset)?;
        match equipment {
            Equipment::Retort | Equipment::Stopwatch => None,
            Equipment::Thread => Some(hand),
            Equipment::Bob | Equipment::Ruler if self.thread_attached => {
                Some(hand + thread_dir(self.angle_deg) * self.length * VISUAL_LENGTH_SCALE)
            }
            Equipment::Bob | Equipment::Ruler => None,
            Equipment::Protractor => Some(hand),
        }
    }

    pub fn resolve_drop(
        &mut self,
        equipment: Equipment,
        at: Vec2,
        hand_offset: Vec2,
        retort_anchor: Vec2,
    ) -> DropOutcome {
        match equipment {
            Equipment::Retort => {
                self.retort = Some(RetortBody {
                    base: vec2(
                        at.x - retort_anchor.x,
                        (at.y - retort_anchor.y).max(TABLE_TOP),
                    ),
                    velocity_y: 0.0,
                });
                DropOutcome::Placed
            }
            Equipment::Thread => {
                if self
                    .snap_target(equipment, hand_offset)
                    .is_some_and(|target| at.distance(target) <= SNAP_RADIUS)
                {
                    self.thread_attached = true;
                    DropOutcome::Placed
                } else if self.retort.is_some() {
                    DropOutcome::Returned(PLACE_THREAD)
                } else {
                    DropOutcome::Returned(NEED_RETORT)
                }
            }
            Equipment::Bob => {
                if self
                    .snap_target(equipment, hand_offset)
                    .is_some_and(|target| at.distance(target) <= SNAP_RADIUS)
                {
                    self.bob_attached = true;
                    DropOutcome::Placed
                } else if self.thread_attached {
                    DropOutcome::Returned(PLACE_BOB)
                } else {
                    DropOutcome::Returned(NEED_THREAD)
                }
            }
            Equipment::Stopwatch => DropOutcome::Returned(PLACE_STOPWATCH),
            Equipment::Ruler => {
                if let (Some(hand), Some(end)) =
                    (self.hand(hand_offset), self.thread_end(hand_offset))
                {
                    if distance_to_segment(at, hand, end) <= SNAP_RADIUS {
                        self.ruler_attached = true;
                        DropOutcome::Placed
                    } else {
                        DropOutcome::Returned(PLACE_RULER)
                    }
                } else {
                    DropOutcome::Returned(NEED_THREAD)
                }
            }
            Equipment::Protractor => {
                if let Some(hand) = self.hand(hand_offset) {
                    if at.distance(hand) <= SNAP_RADIUS {
                        self.protractor_attached = true;
                        DropOutcome::Placed
                    } else {
                        DropOutcome::Returned(PLACE_PROTRACTOR)
                    }
                } else {
                    DropOutcome::Returned(NEED_RETORT)
                }
            }
        }
    }

    pub fn set_length(&mut self, length: f32) -> bool {
        let next = ((length * 100.0).round() / 100.0).clamp(MIN_LENGTH, MAX_LENGTH);
        if (next - self.length).abs() > f32::EPSILON {
            self.length = next;
            true
        } else {
            false
        }
    }

    pub fn set_angle(&mut self, angle_deg: f32) -> bool {
        let next = angle_deg.round().clamp(MIN_ANGLE, MAX_ANGLE);
        if (next - self.angle_deg).abs() > f32::EPSILON {
            self.angle_deg = next;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HAND_OFFSET: Vec2 = vec2(0.58, 2.23);
    const RETORT_ANCHOR: Vec2 = vec2(0.23, 0.0);

    fn with_retort() -> Assembly {
        let mut assembly = Assembly::fresh();
        assembly.resolve_drop(
            Equipment::Retort,
            vec2(0.0, TABLE_TOP),
            HAND_OFFSET,
            RETORT_ANCHOR,
        );
        assembly
    }

    #[test]
    fn complete_setup_places_every_card_and_centers_the_hand() {
        let mut assembly = Assembly::fresh();
        assembly.complete_setup(0.0, HAND_OFFSET);
        assert_eq!(assembly.hand(HAND_OFFSET), Some(vec2(0.0, HAND_OFFSET.y)));
        assert!(assembly.thread_attached);
        assert!(assembly.bob_attached);
        assert!(assembly.stopwatch_placed);
        assert!(assembly.ruler_attached);
        assert!(assembly.protractor_attached);
        assert!(
            Equipment::ALL
                .into_iter()
                .all(|equipment| !assembly.card_available(equipment))
        );
    }

    #[test]
    fn retort_falls_and_rests_on_table() {
        let mut assembly = Assembly::fresh();
        assembly.resolve_drop(
            Equipment::Retort,
            vec2(1.0, 1.0),
            HAND_OFFSET,
            RETORT_ANCHOR,
        );
        let retort = assembly.retort.as_mut().unwrap();
        assert!(retort.base.y > TABLE_TOP);

        for _ in 0..600 {
            retort.step(9.81, 1.0 / 60.0);
            assert!(retort.base.y >= TABLE_TOP);
        }
        assert_eq!(retort.base.y, TABLE_TOP);
        assert_eq!(retort.velocity_y, 0.0);
    }

    #[test]
    fn retort_slides_along_table() {
        let mut retort = RetortBody {
            base: vec2(0.0, 0.0),
            velocity_y: 1.0,
        };
        retort.slide_to(2.5);
        assert_eq!(retort.base, vec2(2.5, TABLE_TOP));
        assert_eq!(retort.velocity_y, 0.0);
    }

    #[test]
    fn thread_returns_with_the_right_message() {
        let mut assembly = Assembly::fresh();
        let hand = vec2(0.0, 2.0);
        assert_eq!(
            assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Returned(NEED_RETORT)
        );

        assembly = with_retort();
        let hand = assembly.hand(HAND_OFFSET).unwrap();
        assert_eq!(
            assembly.resolve_drop(
                Equipment::Thread,
                hand + vec2(2.0, 0.0),
                HAND_OFFSET,
                RETORT_ANCHOR,
            ),
            DropOutcome::Returned(PLACE_THREAD)
        );
        assert_eq!(
            assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Placed
        );
        assert!(assembly.thread_attached);
    }

    #[test]
    fn bob_returns_with_the_right_message_and_snaps_to_thread_end() {
        let mut assembly = with_retort();
        let hand = assembly.hand(HAND_OFFSET).unwrap();
        let at = vec2(0.0, hand.y);

        assert_eq!(
            assembly.resolve_drop(Equipment::Bob, at, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Returned(NEED_THREAD)
        );

        assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR);
        let end = assembly.snap_target(Equipment::Bob, HAND_OFFSET).unwrap();
        assert_eq!(
            end,
            hand + thread_dir(DEFAULT_ANGLE) * DEFAULT_LENGTH * VISUAL_LENGTH_SCALE
        );

        assert_eq!(
            assembly.resolve_drop(
                Equipment::Bob,
                end + vec2(2.0, 0.0),
                HAND_OFFSET,
                RETORT_ANCHOR,
            ),
            DropOutcome::Returned(PLACE_BOB)
        );
        assert_eq!(
            assembly.resolve_drop(Equipment::Bob, end, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Placed
        );
        assert!(assembly.bob_attached);
    }

    #[test]
    fn snap_targets_exist_only_for_the_current_drag_target() {
        let mut assembly = Assembly::fresh();
        assert!(
            assembly
                .snap_target(Equipment::Thread, HAND_OFFSET)
                .is_none()
        );
        assert!(assembly.snap_target(Equipment::Bob, HAND_OFFSET).is_none());
        assert!(
            assembly
                .snap_target(Equipment::Ruler, HAND_OFFSET)
                .is_none()
        );
        assert!(
            assembly
                .snap_target(Equipment::Protractor, HAND_OFFSET)
                .is_none()
        );

        assembly = with_retort();
        assert!(
            assembly
                .snap_target(Equipment::Retort, HAND_OFFSET)
                .is_none()
        );
        assert!(
            assembly
                .snap_target(Equipment::Stopwatch, HAND_OFFSET)
                .is_none()
        );
        assert!(
            assembly
                .snap_target(Equipment::Thread, HAND_OFFSET)
                .is_some()
        );
        assert!(assembly.snap_target(Equipment::Bob, HAND_OFFSET).is_none());
        assert!(
            assembly
                .snap_target(Equipment::Ruler, HAND_OFFSET)
                .is_none()
        );
        assert!(
            assembly
                .snap_target(Equipment::Protractor, HAND_OFFSET)
                .is_some()
        );

        let hand = assembly.hand(HAND_OFFSET).unwrap();
        assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR);
        assert!(assembly.snap_target(Equipment::Bob, HAND_OFFSET).is_some());
        assert!(
            assembly
                .snap_target(Equipment::Ruler, HAND_OFFSET)
                .is_some()
        );
    }

    #[test]
    fn ruler_snaps_to_thread_and_clamps_length() {
        let mut assembly = with_retort();
        let hand = assembly.hand(HAND_OFFSET).unwrap();
        assert_eq!(
            assembly.resolve_drop(Equipment::Ruler, hand, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Returned(NEED_THREAD)
        );

        assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR);
        let end = assembly.thread_end(HAND_OFFSET).unwrap();
        assert_eq!(
            assembly.resolve_drop(
                Equipment::Ruler,
                end + vec2(2.0, 0.0),
                HAND_OFFSET,
                RETORT_ANCHOR,
            ),
            DropOutcome::Returned(PLACE_RULER)
        );
        assert_eq!(
            assembly.resolve_drop(Equipment::Ruler, end, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Placed
        );
        assert!(assembly.ruler_attached);

        assert!(assembly.set_length(0.01));
        assert_eq!(assembly.length, MIN_LENGTH);
        assert!(assembly.set_length(5.0));
        assert_eq!(assembly.length, MAX_LENGTH);
        assert!(assembly.set_length(0.456));
        assert_eq!(assembly.length, 0.46);
    }

    #[test]
    fn protractor_snaps_to_pivot_and_clamps_angle() {
        let mut assembly = Assembly::fresh();
        let hand = vec2(0.0, 2.0);
        assert_eq!(
            assembly.resolve_drop(Equipment::Protractor, hand, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Returned(NEED_RETORT)
        );

        assembly = with_retort();
        let hand = assembly.hand(HAND_OFFSET).unwrap();
        assert_eq!(
            assembly.resolve_drop(
                Equipment::Protractor,
                hand + vec2(2.0, 0.0),
                HAND_OFFSET,
                RETORT_ANCHOR,
            ),
            DropOutcome::Returned(PLACE_PROTRACTOR)
        );
        assert_eq!(
            assembly.resolve_drop(Equipment::Protractor, hand, HAND_OFFSET, RETORT_ANCHOR),
            DropOutcome::Placed
        );
        assert!(assembly.protractor_attached);

        assert!(assembly.set_angle(-20.0));
        assert_eq!(assembly.angle_deg, MIN_ANGLE);
        assert!(assembly.set_angle(120.0));
        assert_eq!(assembly.angle_deg, MAX_ANGLE);
        assert!(assembly.set_angle(45.4));
        assert_eq!(assembly.angle_deg, 45.0);
    }
}
