// SPDX-License-Identifier: GPL-2.0-or-later
//! Original vector artwork, rendered at device resolution without external images.
use day_pieces::prelude::*;
pub const COLORS: [Color; 4] = [
    Color::hex(0xFF615D),
    Color::hex(0x05BBDC),
    Color::hex(0x80CB3D),
    Color::hex(0xFFC332),
];
/// Falling confetti `time` seconds in. None under reduced motion, where it is decoration only.
pub fn confetti(d: &mut Draw, size: Size, time: f64) {
    if day_core::reduce_motion() {
        return;
    }
    for i in 0..60 {
        let phase = (time * 0.48 + i as f64 * 0.137) % 1.;
        let x = (i as f64 * 0.61803398875 % 1.) * size.width + (time * 2. + i as f64).sin() * 12.;
        let y = phase * size.height;
        d.transformed(
            Affine::rotate(Angle::deg(time * 100. + i as f64 * 37.)).then(Affine::translate(x, y)),
            |d| {
                d.fill(
                    Shape::RoundedRect(Rect::new(-2., -4., 4., 8.), 1.),
                    COLORS[i % 4],
                );
            },
        );
    }
}

/// Flood the board with its winning color as the confetti falls. A tied board stays neutral.
pub fn finish(d: &mut Draw, size: Size, time: f64, winners: &[usize]) {
    if let Some(color) = crate::multiplayer::winner_color(winners) {
        let fade = if day_core::reduce_motion() {
            1.0
        } else {
            (time / 0.28).clamp(0.0, 1.0)
        };
        d.fill(
            Shape::Rect(Rect::new(0., 0., size.width, size.height)),
            Color::rgba(color.r, color.g, color.b, 0.38 * fade),
        );
    }
    confetti(d, size, time);
}

/// Draw a shared-device thumb control in board coordinates. The inner ring follows
/// the finger within the fixed outer rim.
pub fn joystick(d: &mut Draw, center: Point, scale: f64, color: Color, offset: Point) {
    let disc = |d: &mut Draw, center: Point, radius: f64, color: Color| {
        let r = radius * scale;
        d.fill(
            Shape::Ellipse(Rect::new(center.x - r, center.y - r, r * 2.0, r * 2.0)),
            color,
        );
    };
    let length = offset.x.hypot(offset.y).max(1.0);
    let follow = length.min(13.0) / length * scale;
    let thumb = Point::new(center.x + offset.x * follow, center.y + offset.y * follow);
    disc(d, center, 44.0, Color::BLACK);
    disc(d, center, 39.0, color);
    disc(
        d,
        thumb,
        32.0,
        Color::rgb(color.r * 0.70, color.g * 0.70, color.b * 0.70),
    );
    disc(d, thumb, 27.0, color);
    disc(d, thumb, 21.0, Color::BLACK);
}
