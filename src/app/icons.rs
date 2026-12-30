//! Los íconos de la maqueta, dibujados con los mismos trazos que sus SVG: sin letras de íconos ni
//! imágenes que cargar.
//!
//! Los de la pantalla grande y los Ajustes salen de un cuadro de 24 × 24. Los de los botones de la
//! ventanita y los de la tirita tienen el tamaño con el que están en la maqueta.

use std::f32::consts::{PI, TAU};

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Icon {
    Gear,
    Dots,
    Pencil,
    Trash,
    Plus,
    Up,
    Down,
    Close,
    Lock,
    // Los botones de la ventanita.
    Stop,
    Pause,
    Play,
    Mic,
    MicOff,
    Camera,
    Scenes,
    Expand,
    // Las señales de la tirita.
    SignMic,
    SignPause,
    SignLoad,
    SignNetwork,
    SignDisk,
    // Los tipos de fuente en la lista de la pantalla grande.
    SourceDisplay,
    SourceWindow,
    SourceWebcam,
    SourceImage,
    SourceText,
    SourceAlerts,
    SourceChat,
    // Los audios.
    AudioSystem,
    AudioMic,
    AudioProgram,
}

/// Dibuja en coordenadas de la maqueta: `at` es el origen y `k` cuánto mide cada unidad.
struct Pen<'a> {
    painter: &'a Painter,
    at: Pos2,
    k: f32,
    stroke: Stroke,
}

impl Pen<'_> {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.at + vec2(x, y) * self.k
    }

    /// Una línea con las puntas y las esquinas redondas, como en la maqueta (egui las corta rectas).
    fn path(&self, points: Vec<Pos2>, closed: bool) {
        for &p in &points {
            self.painter.circle_filled(p, self.stroke.width / 2.0, self.stroke.color);
        }
        self.painter.add(if closed { Shape::closed_line(points, self.stroke) } else { Shape::line(points, self.stroke) });
    }

    fn open(&self, points: &[(f32, f32)]) {
        self.path(points.iter().map(|&(x, y)| self.p(x, y)).collect(), false);
    }

    fn closed(&self, points: &[(f32, f32)]) {
        self.path(points.iter().map(|&(x, y)| self.p(x, y)).collect(), true);
    }

    /// Un arco de centro `(x, y)`, de un ángulo a otro (cero a la derecha, creciendo hacia abajo).
    fn arc(&self, x: f32, y: f32, r: f32, from: f32, to: f32) {
        self.path(arc(x, y, r, from, to).map(|(x, y)| self.p(x, y)).collect(), false);
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.p(x, y), vec2(w, h) * self.k)
    }

    fn frame(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.painter.rect_stroke(self.rect(x, y, w, h), r * self.k, self.stroke, StrokeKind::Middle);
    }

    fn fill(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.painter.rect_filled(self.rect(x, y, w, h), r * self.k, self.stroke.color);
    }

    fn ring(&self, x: f32, y: f32, r: f32) {
        self.painter.circle_stroke(self.p(x, y), r * self.k, self.stroke);
    }

    fn dot(&self, x: f32, y: f32, r: f32) {
        self.painter.circle_filled(self.p(x, y), r * self.k, self.stroke.color);
    }
}

fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> impl Iterator<Item = (f32, f32)> {
    const STEPS: usize = 14;
    (0..=STEPS).map(move |i| {
        let a = from + (to - from) * i as f32 / STEPS as f32;
        (x + r * a.cos(), y + r * a.sin())
    })
}

/// Dibuja `icon` centrado en `c`. `k` es 1 en el tamaño de la maqueta: 22 de lado los de la pantalla
/// grande, unos 30 los botones de la ventanita y 28 las señales de la tirita.
pub(super) fn paint_icon(painter: &Painter, icon: Icon, c: Pos2, k: f32, color: Color32) {
    use Icon::*;
    match icon {
        Stop | Pause | Play | Mic | MicOff | Camera | Scenes | Expand => {
            let pen = Pen { painter, at: c, k, stroke: Stroke::new(2.6 * k, color) };
            match icon {
                Stop => pen.fill(-12.0, -12.0, 24.0, 24.0, 3.0),
                Pause => {
                    pen.fill(-11.0, -12.0, 8.0, 24.0, 2.0);
                    pen.fill(3.0, -12.0, 8.0, 24.0, 2.0);
                }
                Play => {
                    let points = [(-9.0, -13.0), (11.0, 0.0), (-9.0, 13.0)].map(|(x, y)| pen.p(x, y)).to_vec();
                    painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
                }
                Mic | MicOff => {
                    pen.fill(-7.0, -16.0, 14.0, 20.0, 7.0);
                    pen.arc(0.0, -2.0, 13.0, PI, 0.0);
                    pen.open(&[(0.0, 11.0), (0.0, 16.0)]);
                    if icon == MicOff {
                        let slash = Pen { painter, at: c, k, stroke: Stroke::new(3.0 * k, super::theme::colors().accent) };
                        slash.open(&[(-15.0, 17.0), (15.0, -17.0)]);
                    }
                }
                Camera => {
                    pen.closed(&[(-16.0, -7.0), (-9.0, -7.0), (-6.0, -12.0), (6.0, -12.0), (9.0, -7.0), (16.0, -7.0), (16.0, 13.0), (-16.0, 13.0)]);
                    pen.ring(0.0, 2.0, 5.5);
                }
                Scenes => {
                    pen.frame(-13.0, -6.0, 20.0, 17.0, 3.0);
                    let mut back = vec![pen.p(-7.0, -13.0)];
                    back.extend(arc(10.0, -10.0, 3.0, -PI / 2.0, 0.0).map(|(x, y)| pen.p(x, y)));
                    back.push(pen.p(13.0, 4.0));
                    pen.path(back, false);
                }
                _ => {
                    pen.open(&[(3.0, -13.0), (14.0, -13.0), (14.0, -2.0)]);
                    pen.open(&[(14.0, -13.0), (3.0, -2.0)]);
                    pen.open(&[(-3.0, 15.0), (-14.0, 15.0), (-14.0, 4.0)]);
                    pen.open(&[(-14.0, 15.0), (-3.0, 4.0)]);
                }
            }
        }
        SignMic | SignPause | SignLoad | SignNetwork | SignDisk => {
            // En la maqueta cada señal ocupa 28 de ancho, a lo alto de la tirita (44).
            let pen = Pen { painter, at: c - vec2(14.0, 22.0) * k, k, stroke: Stroke::new(2.2 * k, color) };
            match icon {
                SignMic => {
                    pen.frame(9.0, 10.0, 10.0, 14.0, 5.0);
                    pen.arc(14.0, 20.0, 9.0, PI, 0.0);
                    pen.open(&[(14.0, 29.0), (14.0, 33.0)]);
                    pen.open(&[(4.0, 33.0), (24.0, 10.0)]);
                }
                SignPause => {
                    pen.fill(7.0, 13.0, 5.0, 18.0, 1.5);
                    pen.fill(16.0, 13.0, 5.0, 18.0, 1.5);
                }
                SignLoad => {
                    pen.frame(6.0, 14.0, 16.0, 16.0, 2.5);
                    for x in [10.0, 14.0, 18.0] {
                        pen.open(&[(x, 10.0), (x, 12.0)]);
                        pen.open(&[(x, 32.0), (x, 34.0)]);
                    }
                    for y in [18.0, 26.0] {
                        pen.open(&[(2.0, y), (4.0, y)]);
                        pen.open(&[(24.0, y), (26.0, y)]);
                    }
                }
                SignNetwork => {
                    pen.dot(14.0, 31.0, 2.4);
                    pen.arc(14.0, 31.0, 9.0, -PI * 0.76, -PI * 0.24);
                    pen.arc(14.0, 31.0, 16.0, -PI * 0.74, -PI * 0.26);
                }
                _ => {
                    pen.frame(3.0, 13.0, 22.0, 18.0, 3.0);
                    pen.open(&[(3.0, 24.0), (25.0, 24.0)]);
                    pen.dot(20.0, 27.6, 1.4);
                }
            }
        }
        _ => {
            let k = k * 22.0 / 24.0;
            let pen = Pen { painter, at: c - Vec2::splat(12.0 * k), k, stroke: Stroke::new(2.2 * k, color) };
            match icon {
                Gear => {
                    pen.closed(&[
                        (10.0, 3.0), (14.0, 3.0), (14.6, 5.6), (16.4, 6.6), (18.9, 5.8), (20.9, 9.2), (19.0, 11.0), (19.0, 13.0),
                        (20.9, 14.8), (18.9, 18.2), (16.4, 17.4), (14.6, 18.4), (14.0, 21.0), (10.0, 21.0), (9.4, 18.4), (7.6, 17.4),
                        (5.1, 18.2), (3.1, 14.8), (5.0, 13.0), (5.0, 11.0), (3.1, 9.2), (5.1, 5.8), (7.6, 6.6), (9.4, 5.6),
                    ]);
                    pen.ring(12.0, 12.0, 3.0);
                }
                Pencil => pen.closed(&[(4.0, 20.0), (5.0, 15.0), (16.0, 4.0), (20.0, 8.0), (9.0, 19.0)]),
                Trash => {
                    pen.open(&[(4.0, 7.0), (20.0, 7.0)]);
                    pen.open(&[(10.0, 11.0), (10.0, 17.0)]);
                    pen.open(&[(14.0, 11.0), (14.0, 17.0)]);
                    pen.open(&[(6.0, 7.0), (7.0, 20.0), (17.0, 20.0), (18.0, 7.0)]);
                    pen.open(&[(9.0, 7.0), (9.0, 4.0), (15.0, 4.0), (15.0, 7.0)]);
                }
                Plus => {
                    pen.open(&[(12.0, 5.0), (12.0, 19.0)]);
                    pen.open(&[(5.0, 12.0), (19.0, 12.0)]);
                }
                Up => {
                    pen.open(&[(12.0, 19.0), (12.0, 5.0)]);
                    pen.open(&[(6.0, 11.0), (12.0, 5.0), (18.0, 11.0)]);
                }
                Down => {
                    pen.open(&[(12.0, 5.0), (12.0, 19.0)]);
                    pen.open(&[(6.0, 13.0), (12.0, 19.0), (18.0, 13.0)]);
                }
                Close => {
                    pen.open(&[(6.0, 6.0), (18.0, 18.0)]);
                    pen.open(&[(18.0, 6.0), (6.0, 18.0)]);
                }
                Lock => {
                    pen.frame(6.0, 11.0, 12.0, 9.0, 2.0);
                    pen.arc(12.0, 10.0, 4.0, PI, TAU);
                }
                SourceDisplay => {
                    pen.frame(3.0, 4.0, 18.0, 12.0, 2.0);
                    pen.open(&[(8.0, 20.0), (16.0, 20.0)]);
                    pen.open(&[(12.0, 16.0), (12.0, 20.0)]);
                }
                SourceWindow => {
                    pen.frame(3.0, 7.0, 18.0, 10.0, 4.0);
                    pen.open(&[(7.0, 12.0), (11.0, 12.0)]);
                    pen.open(&[(9.0, 10.0), (9.0, 14.0)]);
                    pen.dot(15.5, 11.5, 0.9);
                    pen.dot(17.5, 13.0, 0.9);
                }
                AudioSystem => {
                    pen.closed(&[(4.0, 9.5), (8.0, 9.5), (13.0, 5.0), (13.0, 19.0), (8.0, 14.5), (4.0, 14.5)]);
                    pen.arc(13.0, 12.0, 4.5, -PI / 3.0, PI / 3.0);
                    pen.arc(13.0, 12.0, 8.0, -PI / 3.0, PI / 3.0);
                }
                AudioMic => {
                    pen.frame(9.0, 3.0, 6.0, 11.0, 3.0);
                    pen.arc(12.0, 11.0, 6.5, PI, 0.0);
                    pen.open(&[(12.0, 17.5), (12.0, 21.0)]);
                }
                AudioProgram => {
                    pen.open(&[(9.5, 17.5), (9.5, 5.5), (19.0, 4.0), (19.0, 15.5)]);
                    pen.ring(7.0, 17.5, 2.5);
                    pen.ring(16.5, 15.5, 2.5);
                }
                SourceWebcam => {
                    pen.frame(3.0, 6.0, 13.0, 12.0, 2.0);
                    pen.closed(&[(16.0, 10.0), (21.0, 7.0), (21.0, 17.0), (16.0, 14.0)]);
                }
                SourceImage => {
                    pen.frame(3.0, 4.0, 18.0, 16.0, 2.0);
                    pen.ring(9.0, 9.0, 1.6);
                    pen.open(&[(21.0, 16.0), (16.0, 11.0), (10.0, 17.0), (8.0, 15.0), (3.0, 20.0)]);
                }
                SourceText => {
                    pen.open(&[(5.0, 6.0), (19.0, 6.0)]);
                    pen.open(&[(12.0, 6.0), (12.0, 19.0)]);
                    pen.open(&[(8.0, 19.0), (16.0, 19.0)]);
                }
                SourceAlerts => {
                    pen.arc(12.0, 8.0, 6.0, PI, TAU);
                    pen.open(&[(6.0, 8.0), (6.0, 14.0), (3.0, 17.0), (21.0, 17.0), (18.0, 14.0), (18.0, 8.0)]);
                    pen.arc(12.0, 19.5, 2.0, 0.0, PI);
                }
                SourceChat => {
                    pen.closed(&[(3.0, 5.0), (21.0, 5.0), (21.0, 17.0), (7.0, 17.0), (3.0, 21.0)]);
                }
                _ => {
                    for x in [5.0, 12.0, 19.0] {
                        pen.dot(x, 12.0, 1.9);
                    }
                }
            }
        }
    }
}

/// La campanita de la tirita, girada `angle` radianes alrededor de su parte de arriba.
pub(super) fn paint_bell(painter: &Painter, c: Pos2, k: f32, color: Color32, angle: f32) {
    let (sin, cos) = angle.sin_cos();
    let turn = |(x, y): (f32, f32)| {
        let y = y + 13.0;
        c + vec2(x * cos - y * sin, x * sin + y * cos - 13.0) * k
    };
    let curve = |[a, b, c, d]: [(f32, f32); 4]| {
        (1..=8).map(move |i| {
            let t = i as f32 / 8.0;
            let u = 1.0 - t;
            let mix = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
            (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
        })
    };
    let mut body = vec![(-12.0, 9.0), (12.0, 9.0)];
    body.extend(curve([(12.0, 9.0), (9.0, 6.0), (8.0, 3.0), (8.0, -4.0)]));
    body.extend(arc(0.0, -4.0, 8.0, 0.0, -PI));
    body.extend(curve([(-8.0, -4.0), (-8.0, 3.0), (-9.0, 6.0), (-12.0, 9.0)]));
    let pen = Pen { painter, at: c, k, stroke: Stroke::new(2.4 * k, color) };
    pen.path(body.into_iter().map(turn).collect(), true);
    let open = (1.803f32).atan2(3.0);
    pen.path(arc(0.0, 11.2, 3.5, PI - open, open).map(turn).collect(), false);
}

/// El corazón de las alertas.
pub(super) fn paint_heart(painter: &Painter, c: Pos2, k: f32, color: Color32) {
    let p = |x: f32, y: f32| c + vec2(x, y) * k;
    painter.circle_filled(p(-3.6, -2.6), 4.1 * k, color);
    painter.circle_filled(p(3.6, -2.6), 4.1 * k, color);
    painter.add(Shape::convex_polygon(vec![p(-7.3, -0.8), p(-3.0, -4.0), p(3.0, -4.0), p(7.3, -0.8), p(0.0, 7.6)], color, Stroke::NONE));
}

/// El ícono de Mirilla del encabezado: el mismo dibujo que `docs/images/mirilla-icono.svg`.
pub(super) fn paint_logo(painter: &Painter, rect: Rect) {
    let k = rect.width() / 256.0;
    let p = |x: f32, y: f32| rect.min + vec2(x, y) * k;
    painter.rect_filled(rect, 56.0 * k, super::theme::colors().field);
    let half = |y: f32| {
        (0..=20).map(move |i| {
            let t = i as f32 / 20.0;
            let u = 1.0 - t;
            (u * u * 28.0 + 2.0 * u * t * 128.0 + t * t * 228.0, u * u * 128.0 + 2.0 * u * t * y + t * t * 128.0)
        })
    };
    let eye: Vec<Pos2> = half(26.0).chain(half(230.0).collect::<Vec<_>>().into_iter().rev().skip(1)).map(|(x, y)| p(x, y)).collect();
    let pen = Pen { painter, at: pos2(0.0, 0.0), k: 1.0, stroke: Stroke::new(20.0 * k, super::theme::colors().accent) };
    pen.path(eye, true);
    painter.circle_filled(p(128.0, 128.0), 34.0 * k, super::theme::LIVE);
    painter.circle_filled(p(140.0, 116.0), 9.0 * k, super::theme::colors().text);
}
