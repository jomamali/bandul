use macroquad::math::{Vec2, vec2};

pub(crate) const TABLE_TOP: f32 = 0.0;
pub(crate) const SNAP_RADIUS: f32 = 0.55;
pub(crate) const THREAD_LEN: f32 = 1.6;

pub(crate) const NEED_RETORT: &str = "Please place retort stand first";
pub(crate) const PLACE_THREAD: &str = "Please place thread on the retort stand";
pub(crate) const NEED_THREAD: &str = "Please place thread first";
pub(crate) const PLACE_BOB: &str = "Please place bob on the thread";

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Equipment {
    Retort = 0,
    Thread = 1,
    Bob = 2,
}

impl Equipment {
    pub const ALL: [Self; 3] = [Self::Retort, Self::Thread, Self::Bob];

    fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Equipment::Retort => "Retort stand",
            Equipment::Thread => "Thread",
            Equipment::Bob => "Bob",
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
}

#[derive(Default)]
pub(crate) struct Assembly {
    cards: [bool; 3],
    pub retort: Option<RetortBody>,
    pub thread_attached: bool,
    pub bob_attached: bool,
}

impl Assembly {
    pub fn fresh() -> Self {
        Self {
            cards: [true; 3],
            ..Default::default()
        }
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

    /// Highlight and snap logic share this point and `SNAP_RADIUS`.
    pub fn snap_target(&self, equipment: Equipment, hand_offset: Vec2) -> Option<Vec2> {
        let hand = self.hand(hand_offset)?;
        match equipment {
            Equipment::Retort => None,
            Equipment::Thread => Some(hand),
            Equipment::Bob if self.thread_attached => Some(hand - vec2(0.0, THREAD_LEN)),
            Equipment::Bob => None,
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
        assert_eq!(end, hand - vec2(0.0, THREAD_LEN));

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

        assembly = with_retort();
        assert!(
            assembly
                .snap_target(Equipment::Retort, HAND_OFFSET)
                .is_none()
        );
        assert!(
            assembly
                .snap_target(Equipment::Thread, HAND_OFFSET)
                .is_some()
        );
        assert!(assembly.snap_target(Equipment::Bob, HAND_OFFSET).is_none());

        let hand = assembly.hand(HAND_OFFSET).unwrap();
        assembly.resolve_drop(Equipment::Thread, hand, HAND_OFFSET, RETORT_ANCHOR);
        assert!(assembly.snap_target(Equipment::Bob, HAND_OFFSET).is_some());
    }
}
