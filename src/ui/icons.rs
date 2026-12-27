//! Thin line symbols, drawn on a 24 x 24 grid, so that they look the same on every system without an icon font.

use std::f32::consts::{PI, TAU};

use eframe::egui::{vec2, Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    All,
    Star,
    StarFull,
    Warning,
    Dice,
    Vault,
    Gear,
    Info,
    Lock,
    Search,
    Close,
    Plus,
    Eye,
    EyeOff,
    Copy,
    Open,
    Edit,
    Delete,
    Refresh,
}

/// Draw `icon` in the middle of `area`, `size` points wide.
pub fn paint(p: &Painter, icon: Icon, area: Rect, size: f32, ink: Color32) {
    let origin = area.center() - vec2(size, size) / 2.0;
    let k = size / 24.0;
    let at = |x: f32, y: f32| origin + vec2(x, y) * k;
    let stroke = Stroke::new((1.6 * k).max(1.15), ink);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        p.add(Shape::closed_line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    let circle = |x: f32, y: f32, r: f32| {
        p.circle_stroke(at(x, y), r * k, stroke);
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * k, ink);
    };
    let boxed = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        let r = CornerRadius::same((r * k).round() as u8);
        p.rect_stroke(Rect::from_min_max(at(x0, y0), at(x1, y1)), r, stroke, StrokeKind::Middle);
    };
    // Angles in turns, clockwise from the right.
    let arc = |x: f32, y: f32, rx: f32, ry: f32, from: f32, to: f32| {
        let points: Vec<Pos2> = (0..=24)
            .map(|i| {
                let a = (from + (to - from) * i as f32 / 24.0) * TAU;
                at(x + rx * a.cos(), y + ry * a.sin())
            })
            .collect();
        p.add(Shape::line(points, stroke));
    };
    let eye = || {
        arc(12.0, 17.0, 11.5, 11.0, 0.585, 0.915);
        arc(12.0, 7.0, 11.5, 11.0, 0.085, 0.415);
        circle(12.0, 12.0, 3.0);
    };

    match icon {
        Icon::All => {
            for y in [6.0, 12.0, 18.0] {
                dot(4.5, y, 1.2);
                line(&[(8.5, y), (20.5, y)]);
            }
        }
        Icon::Star | Icon::StarFull => {
            let points: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = PI * (i as f32 / 5.0 - 0.5);
                    let r = if i % 2 == 0 { 9.8 } else { 4.3 };
                    at(12.0 + r * a.cos(), 12.8 + r * a.sin())
                })
                .collect();
            if icon == Icon::StarFull {
                // The star isn't convex: five kites around the middle are.
                for i in 0..5 {
                    let kite = vec![points[i * 2], points[i * 2 + 1], at(12.0, 12.8), points[(i * 2 + 9) % 10]];
                    p.add(Shape::convex_polygon(kite, ink, Stroke::NONE));
                }
            }
            p.add(Shape::closed_line(points, stroke));
        }
        Icon::Warning => {
            closed(&[(12.0, 3.5), (21.5, 20.0), (2.5, 20.0)]);
            line(&[(12.0, 9.5), (12.0, 14.5)]);
            dot(12.0, 17.2, 1.1);
        }
        Icon::Dice => {
            boxed(4.0, 4.0, 20.0, 20.0, 4.0);
            for (x, y) in [(8.5, 8.5), (15.5, 8.5), (12.0, 12.0), (8.5, 15.5), (15.5, 15.5)] {
                dot(x, y, 1.35);
            }
        }
        Icon::Vault => {
            boxed(3.0, 4.0, 21.0, 19.0, 3.0);
            circle(12.0, 11.5, 3.6);
            line(&[(12.0, 11.5), (14.6, 8.9)]);
            line(&[(6.5, 19.0), (6.5, 21.5)]);
            line(&[(17.5, 19.0), (17.5, 21.5)]);
        }
        Icon::Gear => {
            circle(12.0, 12.0, 3.2);
            let n = 8;
            let mut points = Vec::new();
            for i in 0..n {
                let mid = i as f32 / n as f32 * TAU;
                for (off, r) in [(-0.28, 7.0), (-0.17, 9.8), (0.17, 9.8), (0.28, 7.0)] {
                    let a = mid + off;
                    points.push(at(12.0 + r * a.cos(), 12.0 + r * a.sin()));
                }
            }
            p.add(Shape::closed_line(points, stroke));
        }
        Icon::Info => {
            circle(12.0, 12.0, 9.0);
            dot(12.0, 8.0, 1.2);
            line(&[(12.0, 11.3), (12.0, 16.8)]);
        }
        Icon::Lock => {
            boxed(5.0, 10.5, 19.0, 21.0, 2.5);
            line(&[(8.0, 10.5), (8.0, 7.5)]);
            arc(12.0, 7.5, 4.0, 4.0, 0.5, 1.0);
            line(&[(16.0, 7.5), (16.0, 10.5)]);
            dot(12.0, 15.7, 1.4);
        }
        Icon::Search => {
            circle(14.0, 10.0, 6.5);
            line(&[(9.4, 14.6), (3.5, 20.5)]);
        }
        Icon::Close => {
            line(&[(5.0, 5.0), (19.0, 19.0)]);
            line(&[(19.0, 5.0), (5.0, 19.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 4.0), (12.0, 20.0)]);
            line(&[(4.0, 12.0), (20.0, 12.0)]);
        }
        Icon::Eye => eye(),
        Icon::EyeOff => {
            eye();
            line(&[(4.5, 20.0), (19.5, 4.0)]);
        }
        Icon::Copy => {
            boxed(8.0, 8.0, 20.0, 21.0, 2.5);
            line(&[(4.0, 16.0), (4.0, 3.5), (15.5, 3.5)]);
        }
        Icon::Open => {
            line(&[(10.0, 5.0), (4.5, 5.0), (4.5, 19.5), (19.0, 19.5), (19.0, 14.0)]);
            line(&[(11.0, 13.0), (20.0, 4.0)]);
            line(&[(14.0, 4.0), (20.0, 4.0), (20.0, 10.0)]);
        }
        Icon::Edit => {
            closed(&[(4.0, 20.0), (5.0, 15.5), (16.5, 4.0), (20.0, 7.5), (8.5, 19.0)]);
            line(&[(13.8, 6.7), (17.3, 10.2)]);
        }
        Icon::Delete => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.0, 6.5), (9.0, 3.5), (15.0, 3.5), (15.0, 6.5)]);
            line(&[(6.0, 6.5), (7.0, 21.0), (17.0, 21.0), (18.0, 6.5)]);
            line(&[(10.3, 10.5), (10.3, 17.0)]);
            line(&[(13.7, 10.5), (13.7, 17.0)]);
        }
        Icon::Refresh => {
            arc(12.0, 12.0, 8.0, 8.0, -0.08, 0.78);
            line(&[(13.0, 1.2), (13.6, 4.3), (10.3, 6.0)]);
        }
    }
}
