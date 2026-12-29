use std::f32::consts::PI;

use experiment::field::Field;
use experiment::pendulum::Pendulum;
use macroquad::math::vec2;
use uom::si::acceleration::meter_per_second_squared;
use uom::si::angle::degree;
use uom::si::energy::joule;
use uom::si::f32::{Acceleration, Angle, Length, Mass, Time};
use uom::si::length::meter;
use uom::si::mass::kilogram;
use uom::si::time::second;

fn measure_period(field: &Field, length: Length, mass: Mass, amplitude: Angle, dt: Time) -> Time {
    let mut pendulum = Pendulum::ideal(
        vec2(0.0, 0.0),
        length.get::<meter>(),
        amplitude.get::<degree>(),
    );
    pendulum.mass = mass;
    let (mut previous, mut t, mut crossings) =
        (pendulum.angle_deg(), Time::new::<second>(0.0), Vec::new());
    while crossings.len() < 3 {
        pendulum.step_rk4(field, dt);
        t += dt;
        let current = pendulum.angle_deg();
        if previous * current < 0.0 {
            let fraction = previous.abs() / (previous.abs() + current.abs());
            crossings.push(t - dt + dt * fraction);
        }
        previous = current;
    }
    crossings[2] - crossings[0]
}

#[test]
fn measured_period_recovers_field_gravity() {
    let field = Field::default();
    let length = Length::new::<meter>(1.0);
    let amplitude = Angle::new::<degree>(1.0);
    let dt = Time::new::<second>(1.0 / 2000.0);

    let period = measure_period(&field, length, Mass::new::<kilogram>(1.5), amplitude, dt);
    let seconds = period.get::<second>();
    let g_calculated = Acceleration::new::<meter_per_second_squared>(
        4.0 * PI * PI * length.get::<meter>() / (seconds * seconds),
    );

    let g = field.acceleration.get::<meter_per_second_squared>();
    let relative_error = (g_calculated.get::<meter_per_second_squared>() - g).abs() / g;
    assert!(
        relative_error < 0.005,
        "calculated g {g_calculated:?} differs from field.acceleration {:?}",
        field.acceleration
    );
}

#[test]
fn energy_is_conserved() {
    let field = Field::default();
    let dt = Time::new::<second>(1.0 / 2000.0);
    let mut pendulum = Pendulum::ideal(vec2(0.0, 0.0), 1.0, 30.0);
    let initial = pendulum.energy(&field).get::<joule>();

    for _ in 0..20_000 {
        pendulum.step_rk4(&field, dt);
    }

    let final_energy = pendulum.energy(&field).get::<joule>();
    let relative_error = (final_energy - initial).abs() / initial;
    assert!(relative_error < 1e-3, "energy drifted by {relative_error}");
}

#[test]
fn airborne_pendulum_loses_energy() {
    let field = Field::default();
    let dt = Time::new::<second>(1.0 / 2000.0);
    let mut pendulum = Pendulum::new_airborne(vec2(0.0, 0.0), 1.0, 30.0);
    let initial = pendulum.energy(&field).get::<joule>();

    for _ in 0..40_000 {
        pendulum.step_rk4(&field, dt);
    }

    let final_energy = pendulum.energy(&field).get::<joule>();
    let ratio = final_energy / initial;
    assert!(
        (0.96..0.99).contains(&ratio),
        "expected ~e^-0.02 ≈ 0.98 of initial energy, got {ratio}"
    );
}

#[test]
fn period_is_independent_of_mass() {
    let field = Field::default();
    let dt = Time::new::<second>(1.0 / 2000.0);
    let length = Length::new::<meter>(1.0);
    let amplitude = Angle::new::<degree>(1.0);

    let light = measure_period(&field, length, Mass::new::<kilogram>(1.5), amplitude, dt);
    let heavy = measure_period(&field, length, Mass::new::<kilogram>(5.0), amplitude, dt);

    let difference = (heavy - light).get::<second>().abs();
    assert!(
        difference < 1e-3,
        "period changed with mass: {light:?} vs {heavy:?}"
    );
}
