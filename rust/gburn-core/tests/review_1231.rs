//! Review of December 30, 2026: jobs that burnt another power or another shape than the design (fixed in 0.4.59).
use gburn_core::galvo::GalvoOptions;
use gburn_core::gcode::{gcode, GcodeOptions};
use gburn_core::plan::{plan, Machine, Plan};
use gburn_core::{geom, pt, Document, Layer, Mode, Pt};

fn layer(mode: Mode, speed: f64, power: f64) -> Layer {
    Layer::new("L", [0, 0, 0], mode, speed, power)
}
fn doc(layers: Vec<Layer>) -> Document {
    let mut d = Document::default();
    d.layers = layers;
    d
}
fn len(p: &Plan) -> f64 {
    p.strokes.iter().map(|s| s.pts.windows(2).enumerate().filter(|(k, _)| s.pw.as_ref().is_none_or(|w| w[*k] > 0.0)).map(|(_, w)| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum::<f64>()).sum()
}
#[test]
fn a_hole_with_its_own_power_is_filled_solid() {
    for mode in [Mode::Fill, Mode::FillLine, Mode::Offset] {
        let mut d = doc(vec![layer(mode, 100.0, 40.0)]);
        d.layers[0].interval = 1.0;
        d.add(geom::make_rect(0.0, 0.0, 40.0, 40.0), 0);
        let hole = d.add(geom::make_rect(10.0, 10.0, 30.0, 30.0), 0);
        let whole = len(&plan(&d.for_job(), Machine::default()));
        d.find_mut(hole).unwrap().power = Some(50.0);
        let own = len(&plan(&d.for_job(), Machine::default()));
        assert!((own - whole).abs() < 60.0, "{mode:?}: {whole:.0} mm burnt with the hole at 100 %, {own:.0} mm at 50 %");
    }
}

#[test]
fn shared_edges_cut_once_drops_outlines_made_of_short_segments() {
    // a traced / imported outline: a 20 mm circle as 0.04 mm steps
    let mut d = doc(vec![layer(Mode::Line, 10.0, 90.0)]);
    let n = 1570;
    let pts: Vec<Pt> = (0..n).map(|k| (k as f64 / n as f64 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| pt(50.0 + 10.0 * c, 50.0 + 10.0 * s)).collect();
    d.add(geom::make_polyline(&pts, true), 0);
    let all = len(&plan(&d, Machine::default()));
    let once = len(&plan(&d, Machine { remove_overlap: true, ..Default::default() }));
    assert!((all - 62.83).abs() < 0.1);
    assert!((once - all).abs() < 0.2, "one lone circle, {all:.2} mm round: {once:.2} mm of it is cut");
}

#[test]
fn a_line_break_in_the_designs_name_becomes_a_command() {
    let mut d = doc(vec![layer(Mode::Line, 10.0, 50.0)]);
    d.name = "sign\nM3 S1000".into();
    d.add(geom::make_rect(0.0, 0.0, 10.0, 10.0), 0);
    let g = gcode(&d, &plan(&d, Machine::default()), GcodeOptions::default());
    assert!(!g.lines().any(|l| l == "M3 S1000"), "{}", g.lines().take(5).collect::<Vec<_>>().join("\n"));
}

#[test]
fn a_slow_galvo_layer_runs_a_third_slower_than_it_says() {
    let o = GalvoOptions { field_mm: 110.0, ..Default::default() };
    let real = |v: f64| o.speed(v) as f64 * 1000.0 / o.galvos_per_mm();
    let off: Vec<(f64, f64)> = [2.0, 3.0, 5.0, 10.0, 20.0].into_iter().map(|v| (v, real(v))).filter(|(v, r)| (r / v - 1.0).abs() > 0.5 / (v * o.galvos_per_mm() / 1000.0) + 1e-9).collect();
    assert!(off.is_empty(), "further off than the nearest whole unit (asked, sent mm/s): {off:?}");
}
