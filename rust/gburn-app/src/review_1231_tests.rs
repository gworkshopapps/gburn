//! Review of December 30, 2026: things that burnt with another power or at another place than shown (fixed in 0.4.59).

use super::*;

fn app() -> (App, egui::Context) {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    a.doc = Document::default();
    (a.sel, a.layer) = (Vec::new(), 0);
    (a, egui::Context::default())
}

fn rect(a: &mut App, x: f64, y: f64, w: f64, h: f64, layer: usize) -> i32 {
    a.doc.add(geom::make_rect(x, y, x + w, y + h), layer)
}

fn preset(name: &str, power: f64) -> Preset {
    let mut l = gburn_core::Layer::new("x", [1, 2, 3], Mode::Line, 20.0, power);
    l.passes = 2;
    Preset { name: name.into(), mode: Mode::Line, speed: 20.0, power, passes: 2, interval: 0.1, material: "Birch".into(), thickness: "3".into(), layer: Some(l) }
}

fn box_of(cs: &[&gburn_core::Shape]) -> geom::Rect {
    let mut r = geom::Rect::default();
    cs.iter().for_each(|s| r.add_rect(&bounds(&s.contour)));
    r
}

/// xTool S1 (0,0 rear left) picked once, then a front-left diode laser: its jobs stay mirrored
#[test]
fn another_machine_from_the_list_keeps_the_last_ones_mirrored_origin() {
    let pick = |kind: &str| crate::machines::all().iter().find(|m| m.kind == kind && m.bed[0] > 0.0).unwrap();
    let (mut fresh, _) = app();
    rect(&mut fresh, 10.0, 10.0, 30.0, 20.0, 1);
    let (mut a, _) = app();
    a.doc = fresh.doc.clone();
    fresh.apply_machine(pick("grbl"));
    let name = a.name.clone();
    a.apply_machine(pick("xtool"));
    a.apply_machine(pick("grbl"));
    a.name = name;
    let cut = |a: &mut App| a.job_gcode().lines().filter(|l| l.starts_with("G1") || l.starts_with("G0")).take(3).collect::<Vec<_>>().join(" / ");
    assert_eq!(cut(&mut a), cut(&mut fresh), "{}: 0,0 corner {}", a.laser_name, a.machine.grbl_origin);
}

/// the review card on a laser that always burns from the bed says "Current position"; its size leaves out the copies
#[test]
fn the_review_card_says_another_start_and_size_than_the_job_has() {
    let (mut a, _) = app();
    let id = rect(&mut a, 10.0, 10.0, 10.0, 10.0, 1);
    a.doc.arrays.push(gburn_core::VirtualArray { ids: vec![id], cols: 3, rows: 1, dx: 20.0, dy: 0.0, turns: 0, centre: [0.0; 2] });
    (a.device, a.machine.start_from) = (K40_SIM.into(), 1);
    a.show_review = true;
    let ctx = egui::Context::default();
    gcarve_ui::fonts::install(&ctx);
    gcarve_ui::icons::install(&ctx, ICONS);
    theme::apply(&ctx);
    let mut seen = Vec::new();
    for _ in 0..3 {
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| a.review_dialog(ui.ctx()));
        out.textures_delta.clear();
        seen = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    }
    assert_eq!(a.start_from(), 0, "the job runs from the bed");
    let all = seen.join(" | ");
    let (from, size) = (all.contains("Bed (absolute)"), all.contains("50 mm × 10 mm"));
    assert!(from && size, "from the bed: {from}, 50 × 10 mm: {size}; the card: {all}");
}

/// settings pasted onto a layer that follows a material: the next save to the library puts the material's back
#[test]
fn pasted_settings_go_back_to_the_material_at_the_next_library_save() {
    let (mut a, ctx) = app();
    rect(&mut a, 0.0, 0.0, 10.0, 10.0, 2);
    a.presets = vec![preset("cut", 80.0)];
    a.layer = 1;
    a.run(&ctx, "preset:0");
    a.doc.layers[2].power = 12.0;
    a.layer = 2;
    a.run(&ctx, "layercopy");
    a.layer = 1;
    a.run(&ctx, "layerpaste");
    assert_eq!(a.doc.layers[1].power, 12.0);
    a.presets.push(preset("something else", 33.0));
    a.relink(); // what Save to the Material Library and a .clb import do
    assert_eq!(a.doc.layers[1].power, 12.0, "the pasted power");
}

/// a new sub-layer (its own mode and speed) carries the main layer's link
#[test]
fn a_new_sub_layer_turns_into_the_material_at_the_next_library_save() {
    let (mut a, ctx) = app();
    a.presets = vec![preset("cut", 80.0)];
    a.run(&ctx, "preset:0");
    a.run(&ctx, "sub-add");
    let was = (a.doc.layers[0].subs[0].mode, a.doc.layers[0].subs[0].speed);
    a.relink();
    let now = &a.doc.layers[0].subs[0];
    assert_eq!((now.mode, now.speed), was, "the sub-layer as it was made");
}

/// Material Test on a layer that follows a material, then "save the best cell": every cell takes the material's settings
#[test]
fn a_material_tests_cells_all_turn_into_the_material_at_the_next_library_save() {
    let (mut a, ctx) = app();
    a.presets = vec![preset("cut", 80.0)];
    a.run(&ctx, "preset:0");
    a.material_test();
    let powers = |a: &App| a.doc.layers.iter().skip(2).map(|l| l.power).collect::<Vec<_>>();
    let was = powers(&a);
    a.relink();
    assert_eq!(powers(&a), was, "each cell its own power");
}

/// with a sub-layer's tab open, a material goes onto the main layer
#[test]
fn a_material_picked_on_a_sub_layers_tab_changes_the_main_layer() {
    let (mut a, ctx) = app();
    a.presets = vec![preset("cut", 80.0)];
    a.run(&ctx, "sub-add");
    assert_eq!(a.sub, 1, "the new sub-layer is the one on screen");
    let main = a.doc.layers[0].clone();
    a.run(&ctx, "preset:0");
    assert_eq!(a.doc.layers[0].power, main.power, "the main layer was not on screen");
    assert_eq!(a.doc.layers[0].subs[0].power, 80.0);
}

/// a copied shape goes back by layer number: after a layer moved it lands on another one
#[test]
fn a_paste_lands_on_another_layer_after_the_layers_moved() {
    let (mut a, ctx) = app();
    a.sel = vec![rect(&mut a, 0.0, 0.0, 10.0, 10.0, 0)]; // Engrave, 40 %
    rect(&mut a, 50.0, 0.0, 10.0, 10.0, 2); // Score, and Cut, 90 %
    a.run(&ctx, "copy");
    a.layer = 2;
    a.run(&ctx, "layer-up");
    a.run(&ctx, "layer-up");
    a.run(&ctx, "paste");
    let on = &a.doc.layers[a.doc.find(a.sel[0]).unwrap().layer];
    assert_eq!((on.name.as_str(), on.power), ("Engrave", 40.0), "copied off Engrave");
}

/// a shape at 50 % of its layer's power comes out at 100 % after an edit that remakes it
#[test]
fn edits_that_remake_a_shape_drop_its_own_power() {
    let mut lost = Vec::new();
    for cmd in ["split", "bridges-apply", "union", "weld", "join", "trim"] {
        let (mut a, ctx) = app();
        let ids = if cmd == "join" {
            vec![a.doc.add(geom::make_polyline(&[pt(0.0, 0.0), pt(20.0, 0.0)], false), 2), a.doc.add(geom::make_polyline(&[pt(20.0, 0.0), pt(20.0, 20.0)], false), 2)]
        } else {
            vec![rect(&mut a, 0.0, 0.0, 40.0, 40.0, 2), rect(&mut a, 20.0, 20.0, 40.0, 40.0, 2)]
        };
        a.doc.shapes.iter_mut().for_each(|s| s.power = Some(50.0));
        a.sel = ids;
        if cmd == "trim" {
            a.center = pt(30.0, 30.0);
            let at = a.to_screen(pt(30.0, 20.0));
            a.trim_at(at);
        } else {
            a.run(&ctx, cmd);
        }
        let max = a.doc.for_job().layers.iter().enumerate().filter(|(i, _)| a.doc.for_job().shapes.iter().any(|s| s.layer == *i)).map(|(_, l)| l.power).fold(0.0, f64::max);
        assert!(a.doc.shapes.iter().any(|s| !s.contour.nodes.is_empty()));
        if max > 45.1 {
            lost.push(format!("{cmd}: burns at {max} %"));
        }
    }
    assert!(lost.is_empty(), "drawn at 50 % of 90 % = 45 %: {}", lost.join(", "));
}

/// an open end dropped on another layer's line: that line joins the first one's layer
#[test]
fn an_end_dropped_on_another_layers_line_moves_that_line_to_this_layer() {
    let (mut a, _) = app();
    let cut = a.doc.add(geom::make_polyline(&[pt(0.0, 0.0), pt(40.0, 0.0)], false), 2);
    let score = a.doc.add(geom::make_polyline(&[pt(60.0, 0.0), pt(100.0, 0.0)], false), 1);
    (a.sel, a.tool) = (vec![cut], Tool::Nodes);
    let (p, q) = (a.to_screen(pt(40.0, 0.0)), a.to_screen(pt(60.0, 0.0)));
    a.press(p, PointerButton::Primary, false);
    a.drag(q, false);
    a.release(q, false);
    assert!(a.doc.find(score).is_some_and(|s| s.layer == 1), "the 20 % score line now cuts at {} %: {}", a.doc.layers[a.doc.find(cut).unwrap().layer].power, a.status);
}

/// a ring turned by its handle under a text that isn't selected: the text jumps at the next Start
#[test]
fn a_ring_turned_by_its_handle_throws_its_text_off_at_the_next_start() {
    let (mut a, _) = app();
    a.osnap = false;
    a.center = pt(100.0, 100.0);
    let ring = a.doc.add(geom::make_ellipse(100.0, 100.0, 40.0, 40.0), 1);
    a.sel = vec![ring];
    (a.text.0, a.text2.3) = ("SN {n}".into(), true);
    a.place_text();
    let at = |a: &App| box_of(&a.doc.shapes.iter().filter(|s| s.text.is_some()).collect::<Vec<_>>());
    a.sel = vec![ring];
    let was = at(&a);
    let h = a.rotate_handle().unwrap();
    a.press(h, PointerButton::Primary, false);
    for k in 1..=6 {
        a.drag(h + vec2(20.0 * k as f32, 0.0), false);
    }
    a.release(h + vec2(120.0, 0.0), false);
    assert_eq!(at(&a).x0, was.x0, "the text is shown where it was");
    a.restamp_texts(); // Start
    let now = at(&a);
    assert!((now.x0 - was.x0).abs() < 0.05 && (now.y0 - was.y0).abs() < 0.05, "shown at {:.1}, {:.1}; burnt at {:.1}, {:.1}", was.x0, was.y0, now.x0, now.y0);
}

/// ring and text turned together: Start put the text back to the ring's new top
#[test]
fn a_ring_turned_with_its_text_keeps_the_text_where_it_is_shown() {
    for (deg, inside) in [(35.0f64, false), (-80.0, false), (170.0, true)] {
        let (mut a, _) = app();
        let ring = a.doc.add(geom::make_ellipse(100.0, 100.0, 40.0, 30.0), 1);
        a.sel = vec![ring];
        (a.text.0, a.text2.3, a.text_inside) = ("SN {n}".into(), true, inside);
        a.place_text();
        let ids: Vec<i32> = a.doc.shapes.iter().map(|s| s.id).collect();
        for part in [0.6, 0.4] {
            let m = Affine::translate(100.0, 100.0).then(&Affine::rotate((deg * part).to_radians())).then(&Affine::translate(-100.0, -100.0));
            a.doc.transform(&ids, &m);
        }
        let at = |a: &App| box_of(&a.doc.shapes.iter().filter(|s| s.text.is_some()).collect::<Vec<_>>());
        let was = at(&a);
        let again = Document::from_json(&a.doc.to_json()).unwrap(); // saved and opened in between
        a.doc = again;
        a.restamp_texts();
        let now = at(&a);
        assert!((now.x0 - was.x0).abs() < 0.3 && (now.y0 - was.y0).abs() < 0.3, "{deg}: shown at {:.1}, {:.1}; burnt at {:.1}, {:.1}", was.x0, was.y0, now.x0, now.y0);
    }
}

/// Burn only the selected shapes, the selection the original of a virtual array: Frame goes round one cell, the job over all
#[test]
fn frame_goes_round_one_cell_when_all_the_copies_burn() {
    let (mut a, _) = app();
    let id = rect(&mut a, 10.0, 10.0, 20.0, 20.0, 1);
    a.doc.arrays.push(gburn_core::VirtualArray { ids: vec![id], cols: 5, rows: 1, dx: 25.0, dy: 0.0, turns: 0, centre: [0.0; 2] });
    (a.sel, a.only_sel) = (vec![id], true);
    a.connect();
    a.ensure_plan();
    let (mut job, mut frame) = (geom::Rect::default(), geom::Rect::default());
    a.plan.as_ref().unwrap().1.strokes.iter().flat_map(|s| &s.pts).for_each(|p| job.add(*p));
    a.frame_spots().iter().for_each(|p| frame.add(*p));
    assert!(job.x1 <= frame.x1 + 0.1, "the frame ends at X {:.0}, the beam goes to X {:.0}", frame.x1, job.x1);
}

/// a tapered object on the rotary: the warp makes the job taller than the box Frame traces
#[test]
fn frame_leaves_the_taper_warp_out() {
    let (mut a, _) = app();
    rect(&mut a, 10.0, 100.0, 100.0, 40.0, 1);
    (a.machine.rotary, a.machine.diameter, a.machine.mm_per_rot, a.machine.taper) = (true, 80.0, 80.0 * std::f64::consts::PI, [80.0, 40.0]);
    a.connect();
    a.ensure_plan();
    let (mut job, mut frame) = (geom::Rect::default(), geom::Rect::default());
    a.plan.as_ref().unwrap().1.strokes.iter().flat_map(|s| &s.pts).for_each(|p| job.add(*p));
    a.frame_spots().iter().for_each(|p| frame.add(*p));
    assert!((job.h() - frame.h()).abs() < 0.5, "framed {:.0} mm round the object, burnt {:.0} mm", frame.h(), job.h());
}
