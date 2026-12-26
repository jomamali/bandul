mod equipment;
mod field;
mod game;
mod pendulum;
mod resource;
mod window;

use game::Game;
use macroquad::prelude::*;
use window::{window_conf, world_camera};

const DT: f32 = 1.0 / 60.0;

#[macroquad::main(window_conf)]
async fn main() {
    let mut game = Game::init().await.unwrap_or_else(|e| panic!("{e}"));
    let mut acc = 0.0;

    loop {
        acc += get_frame_time().min(0.25);
        while acc >= DT {
            game.update(DT);
            acc -= DT;
        }

        clear_background(Color::from_rgba(20, 24, 30, 255));
        set_camera(&world_camera());
        draw_camera2d_coord_grid(&world_camera(), 2.0, 5);
        game.draw_world();

        set_default_camera();
        game.draw_screen_ui();
        next_frame().await;
    }
}
fn draw_camera2d_coord_grid(camera: &Camera2D, cell_size: f32, label_every: i32) {
    let w = screen_width();
    let h = screen_height();

    // 1. Convert screen corners to world space (handles both Y-down and Y-up cameras)
    let corner_a = camera.screen_to_world(vec2(0.0, 0.0));
    let corner_b = camera.screen_to_world(vec2(w, h));

    let min_x = corner_a.x.min(corner_b.x);
    let max_x = corner_a.x.max(corner_b.x);
    let min_y = corner_a.y.min(corner_b.y);
    let max_y = corner_a.y.max(corner_b.y);

    // Snap visible world bounds to integer grid indices
    let start_col = (min_x / cell_size).floor() as i32;
    let end_col = (max_x / cell_size).ceil() as i32;
    let start_row = (min_y / cell_size).floor() as i32;
    let end_row = (max_y / cell_size).ceil() as i32;

    // Keep line thickness constant in screen pixels regardless of camera zoom
    let px_scale = (max_x - min_x) / w;

    // 2. Draw grid lines in world space
    set_camera(camera);

    for c in start_col..=end_col {
        let x = c as f32 * cell_size;
        let is_axis = c == 0;
        let is_major = c % label_every == 0;

        let (color, thickness) = if is_axis {
            (RED, 2.0 * px_scale)
        } else if is_major {
            (GRAY, 1.5 * px_scale)
        } else {
            (DARKGRAY, 1.0 * px_scale)
        };

        draw_line(x, min_y, x, max_y, thickness, color);
    }

    for r in start_row..=end_row {
        let y = r as f32 * cell_size;
        let is_axis = r == 0;
        let is_major = r % label_every == 0;

        let (color, thickness) = if is_axis {
            (GREEN, 2.0 * px_scale)
        } else if is_major {
            (GRAY, 1.5 * px_scale)
        } else {
            (DARKGRAY, 1.0 * px_scale)
        };

        draw_line(min_x, y, max_x, y, thickness, color);
    }

    // 3. Draw labels in screen space so text stays upright and unscaled
    set_default_camera();
    let font_size = 16.0;

    // Pin labels near screen edges, or follow the 0-axes when visible on screen
    let origin_screen = camera.world_to_screen(vec2(0.0, 0.0));
    let x_label_y = origin_screen.y.clamp(font_size + 4.0, h - 6.0);
    let y_label_x = origin_screen.x.clamp(4.0, w - 48.0);

    for c in start_col..=end_col {
        if c % label_every == 0 && c != 0 {
            let x = c as f32 * cell_size;
            let sx = camera.world_to_screen(vec2(x, 0.0)).x;
            if sx > 24.0 && sx < w - 24.0 {
                draw_text(
                    &format!("{:.0}", x),
                    sx + 4.0,
                    x_label_y - 4.0,
                    font_size,
                    LIGHTGRAY,
                );
            }
        }
    }

    for r in start_row..=end_row {
        if r % label_every == 0 && r != 0 {
            let y = r as f32 * cell_size;
            let sy = camera.world_to_screen(vec2(0.0, y)).y;
            if sy > font_size + 4.0 && sy < h - 8.0 {
                draw_text(
                    &format!("{:.0}", y),
                    y_label_x + 4.0,
                    sy - 4.0,
                    font_size,
                    LIGHTGRAY,
                );
            }
        }
    }

    // Label origin (0, 0) when visible
    if origin_screen.x >= 0.0
        && origin_screen.x <= w
        && origin_screen.y >= 0.0
        && origin_screen.y <= h
    {
        draw_text(
            "0",
            origin_screen.x + 4.0,
            origin_screen.y - 4.0,
            font_size,
            WHITE,
        );
    }
    // Resets camera
    set_camera(camera);
}
fn draw_coord_grid(cell_size: f32, label_every: i32) {
    let w = screen_width();
    let h = screen_height();
    let font_size = 16.0;

    let cols = (w / cell_size).ceil() as i32;
    let rows = (h / cell_size).ceil() as i32;

    // Vertical lines (Macroquad X coordinates)
    for c in 0..=cols {
        let x = c as f32 * cell_size;
        let is_major = c % label_every == 0;
        let color = if is_major { GRAY } else { DARKGRAY };
        let thickness = if is_major { 1.5 } else { 1.0 };

        draw_line(x, 0.0, x, h, thickness, color);

        if is_major && c > 0 {
            draw_text(
                &format!("{:.0}", x),
                x + 4.0,
                font_size + 2.0,
                font_size,
                LIGHTGRAY,
            );
        }
    }

    // Horizontal lines (Macroquad Y coordinates, 0 at top -> +Y down)
    for r in 0..=rows {
        let y = r as f32 * cell_size;
        let is_major = r % label_every == 0;
        let color = if is_major { GRAY } else { DARKGRAY };
        let thickness = if is_major { 1.5 } else { 1.0 };

        draw_line(0.0, y, w, y, thickness, color);

        if is_major && r > 0 {
            draw_text(&format!("{:.0}", y), 4.0, y - 4.0, font_size, LIGHTGRAY);
        }
    }

    // Origin (0, 0) at top-left
    draw_text("0", 4.0, font_size + 2.0, font_size, LIGHTGRAY);
}
