//! Review of December 30, 2026: saving and import (fixed in 0.4.59).
use super::*;

fn app() -> App {
    store::freeze();
    let mut a = App::headless();
    a.run(&egui::Context::default(), "new");
    a
}
fn ctx() -> egui::Context {
    egui::Context::default()
}
fn square(a: &mut App, x: f64) -> i32 {
    let id = a.doc.add(geom::make_rect(x, 0.0, x + 10.0, 10.0), 0);
    a.changed();
    id
}
fn lb(settings: &str, shapes: &str) -> String {
    format!("<LightBurnProject AppVersion=\"1.7.08\" FormatVersion=\"1\">\n{settings}\n{shapes}\n</LightBurnProject>")
}

#[test]
fn choosing_a_machine_leaves_the_saved_one_alone() {
    let mut a = app();
    a.machine.bed = [1600.0, 1000.0];
    a.device = RUIDA_USB.into();
    a.profile_new = "Nova 63".into();
    a.run(&ctx(), "profile-add");
    let saved = a.profiles[0].clone();
    // Laser › Choose Your Machine: a diode laser
    let k = crate::machines::all().iter().position(|m| m.kind == "grbl" && m.bed[0] > 0.0).unwrap();
    a.run(&ctx(), &format!("machinedb:{k}"));
    let now = a.profiles.iter().find(|p| p.0 == "Nova 63").unwrap();
    assert_eq!((now.2.bed, now.1.as_str()), (saved.2.bed, saved.1.as_str()), "the saved Nova 63 after picking {}", crate::machines::all()[k].name());
}

#[test]
fn file_open_of_a_lightburn_project_keeps_the_engrave_layers_settings() {
    let mut a = app();
    let set = "<CutSetting type=\"Cut\"><index Value=\"0\"/><name Value=\"Engrave\"/><maxPower Value=\"12\"/><maxPower2 Value=\"20\"/><speed Value=\"77\"/></CutSetting>";
    a.load("tag.lbrn2", lb(set, "<Shape Type=\"Rect\" CutIndex=\"0\" W=\"10\" H=\"10\" Cr=\"0\"><XForm>1 0 0 1 5 5</XForm></Shape>").as_bytes(), false);
    let l = &a.doc.layers[a.doc.shapes[0].layer];
    assert_eq!((l.mode, l.speed, l.power), (Mode::Line, 77.0, 12.0), "{}", a.status);
}

#[test]
fn edits_that_make_new_shapes_keep_the_power_scale() {
    let mut lost = Vec::new();
    for cmd in ["bridges-apply", "weld", "split", "union", "trim"] {
        let mut a = app();
        let (p, q) = (square(&mut a, 0.0), square(&mut a, 5.0));
        a.doc.shapes.iter_mut().for_each(|s| s.power = Some(20.0));
        a.sel = vec![p, q];
        a.bridge = ["1".into(), "4".into(), "0".into()];
        let before: Vec<i32> = a.doc.shapes.iter().map(|s| s.id).collect();
        if cmd == "trim" {
            a.view = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 400.0));
            (a.scale, a.center) = (10.0, pt(5.0, 5.0));
            let at = a.to_screen(pt(7.0, 0.0));
            a.trim_at(at);
        } else {
            a.run(&ctx(), cmd);
        }
        let new: Vec<_> = a.doc.shapes.iter().filter(|s| !before.contains(&s.id)).collect();
        assert!(!new.is_empty(), "{cmd} made nothing: {}", a.status);
        if new.iter().any(|s| s.power != Some(20.0)) {
            lost.push(cmd);
        }
    }
    assert!(lost.is_empty(), "20 % shapes burn at 100 % after {lost:?}");
}

#[test]
fn a_warp_dragged_with_the_mouse_can_be_saved_and_opened() {
    let mut bad = Vec::new();
    // each time one handle of a 10 mm square is dragged across it, on whole millimetres
    for (x, y) in [(-10.0, 10.0), (-10.0, 12.0), (-10.0, 15.0), (-5.0, 10.0), (12.0, 15.0), (20.0, 5.0)] {
        let mut a = app();
        let id = square(&mut a, 0.0);
        a.view = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 800.0));
        (a.scale, a.center) = (10.0, pt(5.0, 5.0));
        a.sel = vec![id];
        a.run(&ctx(), "warp4");
        let (from, to) = (a.to_screen(pt(0.0, 0.0)), a.to_screen(pt(x, y)));
        a.press(from, PointerButton::Primary, false);
        a.drag(to, false);
        a.release(to, false);
        a.finish_warp();
        match Document::from_json(&a.doc.to_json()) {
            Err(e) => bad.push(format!("({x}, {y}): can't be opened: {e}")),
            Ok(d) if d.shapes.is_empty() => bad.push(format!("({x}, {y}): opens without the shape")),
            _ => {}
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// the box after a LightBurn import names what was left out, per layer, and goes with OK
#[test]
fn a_lightburn_import_says_what_it_left_out() {
    let mut a = app();
    let set = "<CutSetting type=\"Cut\"><index Value=\"4\"/><name Value=\"Side\"/><maxPower Value=\"70\"/><speed Value=\"9\"/><kerf Value=\"0.12\"/></CutSetting>";
    a.load("box.lbrn2", lb(set, "<Shape Type=\"Rect\" CutIndex=\"4\" W=\"10\" H=\"10\" Cr=\"0\" Locked=\"1\"><XForm>1 0 0 1 5 5</XForm></Shape>").as_bytes(), false);
    let (f, r) = a.import_report.clone().unwrap();
    assert_eq!((f.as_str(), &r[0]), ("box.lbrn2", &("Side".to_string(), "kerf 0.12".to_string())));
    assert!(r[1].1.contains("locked") && !a.status.contains('\n') && a.layer < a.doc.layers.len(), "{r:?} {}", a.status);
    // nothing to say about a drawing without cut settings (OK pressed first: the box stays for files picked together)
    a.import_report = None;
    a.load("x.svg", br#"<svg xmlns="http://www.w3.org/2000/svg" width="50mm" height="50mm" viewBox="0 0 50 50"><rect x="1" y="1" width="9" height="9"/></svg>"#, true);
    assert!(a.import_report.is_none());
}

/// a layer with something left out that changes the burn: off, said in the box, and on again with its button
#[test]
fn a_layer_held_back_by_the_import_is_switched_on_in_the_box() {
    let mut a = app();
    let set = "<CutSetting type=\"Cut\"><index Value=\"4\"/><name Value=\"Deep\"/><maxPower Value=\"70\"/><speed Value=\"9\"/><zOffset Value=\"-2\"/></CutSetting>";
    a.load("z.lbrn2", lb(set, "<Shape Type=\"Rect\" CutIndex=\"4\" W=\"10\" H=\"10\" Cr=\"0\"><XForm>1 0 0 1 5 5</XForm></Shape>").as_bytes(), false);
    let k = a.doc.shapes[0].layer;
    assert!(!a.doc.layers[k].output);
    let ctx = ctx();
    gcarve_ui::fonts::install(&ctx);
    let (mut found, mut t) = (None, 0.0);
    let mut frame = |a: &mut App, events: Vec<egui::Event>| {
        t += 0.05;
        let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0))), time: Some(t), events, ..Default::default() };
        let mut out = ctx.run_ui(raw, |ui| a.import_dialog(ui.ctx()));
        out.textures_delta.clear();
        fn walk(s: &egui::Shape, f: &mut Option<Pos2>) {
            match s {
                egui::Shape::Text(t) if t.galley.text() == "Switch on" => *f = Some(t.pos + t.galley.size() / 2.0),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, f)),
                _ => {}
            }
        }
        found = None;
        out.shapes.iter().for_each(|s| walk(&s.shape, &mut found));
        found
    };
    for _ in 0..3 {
        frame(&mut a, vec![]);
    }
    let at = frame(&mut a, vec![]).expect("the box has the button");
    let b = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&mut a, vec![egui::Event::PointerMoved(at)]);
    frame(&mut a, vec![b(true)]);
    frame(&mut a, vec![b(false)]);
    assert!(a.doc.layers[k].output && a.import_report.is_some());
    assert_eq!(frame(&mut a, vec![]), None, "on: nothing left to ask");
}
