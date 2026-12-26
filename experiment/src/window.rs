use macroquad::{
    camera::Camera2D,
    math::{Vec2, vec2},
    window::{Conf, screen_height, screen_width},
};

const VIEW_HEIGHT_TILES: f32 = 8.0; // 8 meters tall

pub(crate) fn world_camera() -> Camera2D {
    let aspect = screen_width() / screen_height();
    let view_w = VIEW_HEIGHT_TILES * aspect;
    Camera2D {
        target: Vec2::ZERO,
        zoom: vec2(2.0 / view_w, -2.0 / VIEW_HEIGHT_TILES),
        ..Default::default()
    }
}
pub(crate) fn window_conf() -> Conf {
    Conf {
        window_title: "Lagrangian Double Pendulum (High-DPI)".to_owned(),
        // Desktop width x height. On wasm, follow canvas
        window_width: 960,
        window_height: 600,
        high_dpi: true,
        sample_count: 4, // 4x MSAA for smooth pendulum rods and circles
        ..Default::default()
    }
}
