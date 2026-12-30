//! Review of December 30, 2026: files that burnt with more power than the layer says (fixed in 0.4.58).
use gburn_core::gcode::{gcode, Flavor, GcodeOptions};
use gburn_core::plan::{plan, Machine};
use gburn_core::{geom, pt, Document, Layer, Mode, Pt};

fn layer(mode: Mode, speed: f64, power: f64) -> Layer {
    Layer::new("L", [0, 0, 0], mode, speed, power)
}
fn doc(layers: Vec<Layer>) -> Document {
    let mut d = Document::default();
    d.layers = layers;
    d
}
/// GRBL as its laser mode runs a file: modal S and feed; burnt G1 moves as (from, to, S, F). `strict`: under M3 a G0 burns
/// as well (no laser mode: $32=0, GRBL before 1.1)
fn grbl(g: &str, strict: bool) -> Vec<(Pt, Pt, f64, f64)> {
    let (mut at, mut s, mut f, mut mode, mut on, mut rel) = (pt(0.0, 0.0), 0.0, 0.0, 0, 0, false);
    let mut out = Vec::new();
    for l in g.lines().filter(|l| !l.starts_with(';')) {
        let (mut to, mut moved) = (at, false);
        for w in l.split_whitespace() {
            let v: f64 = w[1..].parse().unwrap_or(f64::NAN);
            match (&w[..1], w) {
                (_, "G0") => mode = 0,
                (_, "G1") => mode = 1,
                (_, "G91") => rel = true,
                (_, "G90") => rel = false,
                (_, "M3") => on = 3,
                (_, "M4") => on = 4,
                (_, "M5") => on = 0,
                ("S", _) => s = v,
                ("F", _) => f = v,
                ("X", _) => (to.x, moved) = (if rel { at.x + v } else { v }, true),
                ("Y", _) => (to.y, moved) = (if rel { at.y + v } else { v }, true),
                _ => {}
            }
        }
        if moved {
            if s > 0.0 && on != 0 && (mode == 1 || strict && on == 3) && to != at {
                out.push((at, to, s, f));
            }
            at = to;
        }
    }
    out
}

#[test]
fn a_pause_after_a_cut_leaves_the_power_on_for_the_next_layers_overscan() {
    let mut d = doc(vec![layer(Mode::Line, 10.0, 90.0), layer(Mode::Fill, 100.0, 20.0)]);
    d.layers[0].pause_end = 200.0;
    (d.layers[1].overscan, d.layers[1].interval) = (5.0, 2.0);
    d.add(geom::make_rect(0.0, 0.0, 20.0, 20.0), 0);
    d.add(geom::make_rect(50.0, 0.0, 60.0, 10.0), 1);
    for flavor in [Flavor::Grbl, Flavor::Smoothie] {
        let g = gcode(&d, &plan(&d, Machine::default()), GcodeOptions { flavor, ..Default::default() });
        // (Smoothieware: fires in G1 only, its S stays in force; the same walk)
        let bad: Vec<_> = grbl(&g, false).into_iter().filter(|m| m.0.x > 21.0 && (m.0.x.min(m.1.x) < 49.9 || m.0.x.max(m.1.x) > 60.1)).collect();
        assert!(bad.is_empty(), "{flavor:?}: burns the run-up of the engraving: {bad:?}\n{}", g.lines().skip(6).take(16).collect::<Vec<_>>().join("\n"));
    }
}

#[test]
fn a_pause_before_a_zero_power_layer_burns_it_at_the_last_layers_power() {
    let mut d = doc(vec![layer(Mode::Line, 10.0, 90.0), layer(Mode::Line, 100.0, 0.0)]);
    d.layers[1].pause_start = 200.0;
    d.add(geom::make_rect(0.0, 0.0, 20.0, 20.0), 0);
    d.add(geom::make_rect(50.0, 0.0, 60.0, 10.0), 1);
    let g = gcode(&d, &plan(&d, Machine::default()), GcodeOptions::default());
    let bad: Vec<_> = grbl(&g, false).into_iter().filter(|m| m.1.x > 21.0).collect();
    assert!(bad.is_empty(), "a layer at 0 % burns: {bad:?}");
}

#[test]
fn constant_power_with_blank_moves_as_g0_leaves_s_on_over_the_blanks() {
    let mut d = doc(vec![layer(Mode::Image, 100.0, 50.0)]);
    (d.layers[0].interval, d.layers[0].dither, d.layers[0].constant_power) = (1.0, gburn_core::raster::Dither::Grayscale, true);
    let id = d.add(geom::make_rect(0.0, 0.0, 6.0, 1.0), 0);
    d.find_mut(id).unwrap().raster = Some(gburn_core::raster::Raster::from_gray(6, 1, &[0, 0, 255, 255, 0, 0]));
    let g = gcode(&d, &plan(&d, Machine::default()), GcodeOptions { blank_g0: true, home_after: false, ..Default::default() });
    let burnt: f64 = grbl(&g, true).iter().map(|m| (m.1.x - m.0.x).abs()).sum();
    assert!((burnt - 4.0).abs() < 1e-6, "4 of 6 mm are black, {burnt} mm run with M3 and S > 0:\n{g}");
}

#[test]
fn snapmaker_blank_moves_as_g0_run_with_m3_and_the_last_power() {
    let mut d = doc(vec![layer(Mode::Image, 100.0, 50.0)]);
    (d.layers[0].interval, d.layers[0].dither) = (1.0, gburn_core::raster::Dither::Grayscale);
    let id = d.add(geom::make_rect(0.0, 0.0, 6.0, 1.0), 0);
    d.find_mut(id).unwrap().raster = Some(gburn_core::raster::Raster::from_gray(6, 1, &[0, 0, 255, 255, 0, 0]));
    let g = gcode(&d, &plan(&d, Machine::default()), GcodeOptions { blank_g0: true, home_after: false, s_max: 255.0, flavor: Flavor::Snapmaker, ..Default::default() });
    let burnt: f64 = grbl(&g, true).iter().map(|m| (m.1.x - m.0.x).abs()).sum();
    assert!((burnt - 4.0).abs() < 1e-6, "4 of 6 mm are black, {burnt} mm run with M3 and S > 0:\n{g}");
}
