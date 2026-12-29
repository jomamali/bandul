use macroquad::math::{Vec2, vec2};
use uom::si::{
    acceleration::meter_per_second_squared,
    angle::{degree, radian},
    angular_acceleration::radian_per_second_squared,
    angular_velocity::radian_per_second,
    energy::joule,
    f32::{
        Acceleration, Angle, AngularAcceleration, AngularVelocity, Energy, Frequency, Length, Mass,
        Time,
    },
    frequency::hertz,
    length::meter,
    mass::kilogram,
};

use crate::equipment::VISUAL_LENGTH_SCALE;
use crate::field::Field;

#[derive(Clone, Copy)]
pub(crate) struct LagrangianCoordinate {
    coordinate: Angle,
    velocity: AngularVelocity,
}

#[derive(Clone, Copy)]
pub struct Pendulum {
    pub pivot: Vec2,
    pub length: Length,
    pub mass: Mass,
    state: LagrangianCoordinate,
    damping: Frequency,
}

impl Pendulum {
    pub fn new_airborne(pivot: Vec2, length_m: f32, release_angle_deg: f32) -> Self {
        Self {
            pivot,
            length: Length::new::<meter>(length_m),
            mass: Mass::new::<kilogram>(1.5),
            state: LagrangianCoordinate {
                coordinate: Angle::new::<degree>(release_angle_deg),
                velocity: AngularVelocity::new::<radian_per_second>(0.0),
            },
            damping: Frequency::new::<hertz>(1e-3),
        }
    }

    #[allow(unused)]
    pub fn ideal(pivot: Vec2, length_m: f32, release_angle_deg: f32) -> Self {
        Self {
            pivot,
            length: Length::new::<meter>(length_m),
            mass: Mass::new::<kilogram>(1.5),
            state: LagrangianCoordinate {
                coordinate: Angle::new::<degree>(release_angle_deg),
                velocity: AngularVelocity::new::<radian_per_second>(0.0),
            },
            damping: Frequency::new::<hertz>(0.0),
        }
    }

    /// `self::step_rk4` requires the coordinate argument to be decoupled from `self`
    /// because it estimates slope at 4 coordinates simultaneously
    fn d_velocity(
        &self,
        coordinate: Angle,
        velocity: AngularVelocity,
        field_acceleration: &Acceleration,
    ) -> AngularAcceleration {
        let g = field_acceleration;
        let alpha_val = -(*g / self.length).value * coordinate.sin().value
            - self.damping.get::<hertz>() * velocity.get::<radian_per_second>();
        AngularAcceleration::new::<radian_per_second_squared>(alpha_val)
    }

    pub fn step_rk4(&mut self, field: &Field, dt: Time) {
        // Radial velocity (rad/s) and frequency (/s) has the same SI unit, confusing the compiler
        let freq_to_radial_velocity =
            |x: Frequency| AngularVelocity::new::<radian_per_second>(x.get::<hertz>());

        // Evaluates at 4 distinct times within dt
        let dt = dt / 4.0;
        // and then progress to dt
        for _ in 0..4 {
            let (t0, w0) = (self.state.coordinate, self.state.velocity);

            let k1_t: AngularVelocity = w0;
            let k1_w: AngularAcceleration = self.d_velocity(t0, w0, &field.acceleration);

            let k2_t = w0 + freq_to_radial_velocity(k1_w * (0.5 * dt));
            let k2_w = self.d_velocity(
                t0 + Angle::new::<radian>((k1_t * (0.5 * dt)).value),
                k2_t,
                &field.acceleration,
            );

            let k3_t = w0 + freq_to_radial_velocity(k2_w * (0.5 * dt));
            let k3_w = self.d_velocity(
                t0 + Angle::new::<radian>((k2_t * (0.5 * dt)).value),
                k3_t,
                &field.acceleration,
            );

            let k4_t = w0 + freq_to_radial_velocity(k3_w * dt);
            let k4_w = self.d_velocity(
                t0 + Angle::new::<radian>((k3_t * dt).value),
                k4_t,
                &field.acceleration,
            );

            let d_theta = ((k1_t + 2.0 * k2_t + 2.0 * k3_t + k4_t) * (dt / 6.0)).value;
            self.state.coordinate += Angle::new::<radian>(d_theta);
            self.state.velocity +=
                freq_to_radial_velocity((k1_w + 2.0 * k2_w + 2.0 * k3_w + k4_w) * (dt / 6.0));
        }
    }

    pub fn angle_deg(&self) -> f32 {
        self.state.coordinate.get::<degree>()
    }

    #[allow(unused)]
    pub fn energy(&self, field: &Field) -> Energy {
        let m = self.mass.get::<kilogram>();
        let l = self.length.get::<meter>();
        let omega = self.state.velocity.get::<radian_per_second>();
        let theta = self.state.coordinate.get::<radian>();
        let g = field.acceleration.get::<meter_per_second_squared>();
        Energy::new::<joule>(0.5 * m * l * l * omega * omega + m * g * l * (1.0 - theta.cos()))
    }

    /// Convert generalized angles to Y-up world coordinates
    pub fn bob_position(&self) -> Vec2 {
        let t1 = self.state.coordinate;
        let visible_length = self.length.get::<meter>() * VISUAL_LENGTH_SCALE;
        self.pivot
            + vec2(
                visible_length * t1.sin().value,
                -visible_length * t1.cos().value,
            )
    }
}
