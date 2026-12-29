use uom::si::acceleration::meter_per_second_squared;
use uom::si::f32::Acceleration;

pub struct Field {
    pub acceleration: Acceleration,
}

impl Default for Field {
    fn default() -> Self {
        Self {
            acceleration: Acceleration::new::<meter_per_second_squared>(9.806_65),
        }
    }
}
