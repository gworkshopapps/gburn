//! Review of December 30, 2026: settings that reached the job, or didn't, without a word (fixed in 0.4.59).
use super::*;

fn app() -> App {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    a.doc = Document::default();
    a.doc.layers = vec![gburn_core::Layer::new("Cut", [255, 0, 0], Mode::Line, 10.0, 90.0)];
    a.doc.add(geom::make_rect(0.0, 0.0, 10.0, 10.0), 0);
    (a.layer, a.sub, a.sel) = (0, 0, Vec::new());
    a.changed();
    a
}
/// mm run with S > 0 (relative and absolute squares alike)
fn burnt(a: &mut App) -> f64 {
    a.plan = None;
    a.ensure_plan();
    a.plan.as_ref().unwrap().1.cut_mm
}

#[test]
fn repeat_all_stays_in_force_unseen_after_its_sub_layer_is_removed() {
    let mut a = app();
    let ctx = egui::Context::default();
    a.device = "Simulated laser".into();
    let once = burnt(&mut a);
    let sub = a.doc.layers[0].clone();
    a.doc.layers[0].subs.push(sub);
    a.doc.layers[0].global_passes = 3; // Repeat all × 3, shown while there is a sub-layer
    a.sub = 1;
    a.run(&ctx, "sub-del");
    assert!(a.doc.layers[0].subs.is_empty() && !a.is_galvo_device(), "Repeat all isn't shown any more");
    assert_eq!(a.doc.layers[0].passes, 1);
    assert_eq!(burnt(&mut a), once, "mm cut by a one-pass layer");
}

#[test]
fn burn_only_the_selected_with_nothing_selected_exports_everything() {
    let mut a = app();
    a.only_sel = true;
    for cmd in ["gcode", "rd", "egv"] {
        a.status.clear();
        a.run(&egui::Context::default(), cmd);
        assert!(a.status.starts_with("Not exported"), "Start refuses this job, Export writes the whole design: {cmd}: {}", a.status);
    }
}

#[test]
fn a_grayscale_sub_layer_on_a_ruida_gets_no_warning() {
    let mut a = app();
    a.device = RUIDA.into();
    let mut l = gburn_core::Layer::new("Photo", [0, 0, 0], Mode::Image, 100.0, 30.0);
    l.dither = Dither::Grayscale;
    a.doc.layers = vec![l.clone()];
    let id = a.doc.shapes[0].id;
    a.doc.find_mut(id).unwrap().raster = Some(gburn_core::raster::Raster::from_gray(1, 1, &[200]));
    let warns = |a: &App| a.job_problems().iter().any(|p| p.contains("Grayscale burns"));
    assert!(warns(&a));
    a.doc.layers[0].dither = Dither::Stucki;
    a.doc.layers[0].subs = vec![l];
    assert!(warns(&a), "the sub-layer burns every gray at full power as well: {:?}", a.job_problems());
}

#[test]
fn a_ramp_on_a_ruida_burns_at_full_power_to_the_edge_without_a_warning() {
    let mut a = app();
    a.device = RUIDA.into();
    (a.doc.layers[0].mode, a.doc.layers[0].ramp) = (Mode::Fill, 2.0);
    a.changed();
    a.ensure_plan();
    let faint = a.plan.as_ref().unwrap().1.strokes.iter().any(|s| s.pw.as_ref().is_some_and(|w| w.iter().any(|v| *v > 0.0 && *v < 0.5)));
    assert!(faint, "the plan and its preview fade in");
    assert!(a.job_problems().iter().any(|p| p.contains("full power")), "nothing says the .rd doesn't: {:?}", a.job_problems());
}
