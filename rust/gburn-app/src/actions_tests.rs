//! What people do most, done in the whole window with real pointer and key events (December 25, 2026: four faults that
//! no test of a single part had seen: keys behind a question, dead words in a list, Enter in a box, no safety copy).

use super::*;

struct Win {
    a: App,
    ctx: egui::Context,
    t: f64,
}

impl Win {
    fn new() -> Win {
        gcarve_ui::store::freeze();
        let ctx = egui::Context::default();
        gcarve_ui::fonts::install(&ctx);
        gcarve_ui::icons::install(&ctx, ICONS);
        theme::apply(&ctx);
        let mut a = App::for_window();
        (a.welcome, a.prefs.data_seen, a.prefs.skip_review) = (false, true, false);
        let mut w = Win { a, ctx, t: 1.0 };
        w.frame(vec![]);
        w.frame(vec![]);
        w
    }
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<egui::epaint::ClippedShape> {
        self.t += 0.05;
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1280.0, 800.0))), time: Some(self.t), focused: true, events, ..Default::default() };
        let mut out = self.ctx.run_ui(raw, |ui| self.a.window(ui));
        out.textures_delta.clear();
        out.shapes
    }
    fn key(&mut self, key: Key) {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
    }
    /// the lowest such words on screen
    fn find(&mut self, words: &str) -> Option<Pos2> {
        self.frame(vec![]).iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == words => Some(t.visual_bounding_rect().center()),
            _ => None,
        }).max_by(|a, b| a.y.total_cmp(&b.y))
    }
    fn click(&mut self, words: &str) {
        let pos = self.find(words).unwrap_or_else(|| panic!("no {words} on screen"));
        let button = |pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        for e in [egui::Event::PointerMoved(pos), button(true), button(false)] {
            self.frame(vec![e]);
        }
    }
    fn run(&mut self, cmd: &str) {
        let ctx = self.ctx.clone();
        self.a.run(&ctx, cmd);
        self.frame(vec![]);
        self.frame(vec![]);
    }
}

#[test]
fn keys_leave_the_drawing_alone_behind_a_question() {
    let mut w = Win::new();
    w.a.connect();
    w.run("selall");
    let before = w.a.doc.to_json();
    w.run("start");
    assert!(w.a.show_review, "{}", w.a.status);
    for k in [Key::Delete, Key::ArrowRight, Key::ArrowUp, Key::Backspace] {
        w.key(k);
    }
    assert!(w.a.show_review && w.a.doc.to_json() == before, "the job that burns is the one reviewed");
    w.key(Key::Escape);
    assert!(!w.a.show_review && w.a.laser.job_state() != Job::Running, "Esc cancels");
    // the same behind "Unsaved changes": Save would have saved the emptied design
    w.run("selall");
    w.a.changed();
    w.run("new");
    assert!(w.a.confirm.is_some());
    w.key(Key::Delete);
    assert!(w.a.confirm.is_some() && w.a.doc.to_json() == before);
    // and with nothing open Delete does delete
    w.key(Key::Escape);
    w.run("selall");
    w.key(Key::Delete);
    assert!(w.a.doc.shapes.is_empty());
}

#[test]
fn a_click_on_the_words_of_a_settings_page_opens_it() {
    let mut w = Win::new();
    w.run("machine");
    for (words, page) in [("Motion", 1), ("Cut order", 7), ("Work area", 0)] {
        w.click(words);
        assert_eq!(w.a.machine_tab, page, "{words}");
    }
}

#[test]
fn text_is_replaced_by_typing_and_enter_adds_it() {
    let mut w = Win::new();
    let n = w.a.doc.shapes.len();
    w.run("text");
    assert!(w.a.show_text);
    w.frame(vec![egui::Event::Text("Ann".into())]);
    assert_eq!(w.a.text.0, "Ann", "typing replaces the last words");
    w.key(Key::Enter);
    assert!(!w.a.show_text && w.a.doc.shapes.len() > n, "Enter is Add");
    // Esc leaves the field, a second one closes the box, and nothing is added
    let n = w.a.doc.shapes.len();
    w.run("text");
    w.key(Key::Escape);
    w.key(Key::Escape);
    assert!(!w.a.show_text && w.a.doc.shapes.len() == n);
}

#[test]
fn someone_who_never_pauses_still_gets_a_safety_copy() {
    let ctx = egui::Context::default();
    let mut a = App::headless();
    let mut copies = 0;
    for k in 0..40 {
        // an edit a second
        a.t_now = k as f64;
        a.changed();
        let due = a.copy_at;
        a.keep_copy(&ctx);
        copies += usize::from(due.is_some() && a.copy_at.is_none());
    }
    assert!((8..=20).contains(&copies), "{copies} copies in 40 s");
    // a slow one (a big design) comes less often; saved work needs none
    (a.copy_cost, a.copy_at) = (1.0, None);
    a.changed();
    a.keep_copy(&ctx);
    assert_eq!(a.copy_at, Some(a.t_now + 20.0));
    a.mark_clean();
    a.keep_copy(&ctx);
    assert!(a.copy_at.is_none());
}

#[test]
fn esc_ends_what_is_going_on() {
    let mut w = Win::new();
    // a window
    w.run("machine");
    w.key(Key::Escape);
    assert!(!w.a.show_machine);
    // a half-drawn line: nothing of it stays
    let n = w.a.doc.shapes.len();
    w.run("tool:Line");
    w.a.press(pos2(400.0, 300.0), PointerButton::Primary, false);
    w.a.release(pos2(400.0, 300.0), false);
    w.a.press(pos2(500.0, 300.0), PointerButton::Primary, false);
    w.a.release(pos2(500.0, 300.0), false);
    w.key(Key::Escape);
    w.run("tool:Select");
    assert_eq!(w.a.doc.shapes.len(), n);
    // the tour
    w.run("tour");
    assert!(w.a.tour.is_some());
    w.key(Key::Escape);
    assert!(w.a.tour.is_none());
    // and with nothing going on, the selection
    w.run("selall");
    w.key(Key::Escape);
    assert!(w.a.sel.is_empty());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn no_file_window_while_a_job_burns() {
    let mut w = Win::new();
    w.a.connect();
    for _ in 0..20 {
        w.frame(vec![]); // the laser's hello
    }
    w.a.prefs.skip_review = true;
    w.run("start");
    assert!(w.a.job_running(), "{}", w.a.status);
    for cmd in ["import", "saveas", "gcode", "csv", "rungcode"] {
        w.run(cmd);
        assert!(w.a.status.contains("no file window"), "{cmd}: {}", w.a.status);
    }
    w.run("stop");
}

#[test]
fn the_last_message_goes_with_the_next_command() {
    let mut w = Win::new();
    w.run("selnone");
    w.a.sel.clear();
    w.run("copy");
    assert!(w.a.status.starts_with("Nothing is selected"), "{}", w.a.status);
    w.run("selall");
    assert!(!w.a.status.starts_with("Nothing is selected"), "{}", w.a.status);
}

fn png(w: u32, h: u32) -> Vec<u8> {
    gburn_core::raster::Raster::from_gray(w, h, &vec![90u8; (w * h) as usize]).png().unwrap()
}

#[test]
fn an_opened_picture_is_a_new_design_and_lies_on_the_bed() {
    let mut a = App::headless();
    assert!(!a.doc.shapes.is_empty(), "the sample");
    a.load("photo.png", &png(60, 40), false);
    assert_eq!((a.doc.shapes.len(), a.name.as_str()), (1, "photo"), "{}", a.status);
    // imported beside it, with the view in a corner
    a.center = pt(0.0, 0.0);
    a.load("photo2.png", &png(60, 40), true);
    assert_eq!(a.doc.shapes.len(), 2);
    let b = a.doc.bounds_of(&a.sel);
    assert!(b.x0 >= -1e-9 && b.y0 >= -1e-9, "{b:?}");
    // one that doesn't read leaves everything as it was
    a.load("broken.png", b"hello", false);
    assert!(a.doc.shapes.len() == 2 && a.status.starts_with("Couldn't read"), "{}", a.status);
}

#[test]
fn a_file_that_does_not_read_leaves_the_design_its_own_file() {
    let mut a = App::headless();
    a.cloud_id = "d1".into();
    for (name, bytes) in [("x.svg", &b"hello"[..]), ("e.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60mm\" height=\"40mm\"></svg>")] {
        a.load(name, bytes, false);
        assert!(a.status.contains("nothing in it to cut or engrave"), "{}", a.status);
        assert_eq!(a.cloud_id, "d1");
        assert!(!a.doc.shapes.is_empty());
    }
}

#[test]
fn sharp_corners_draw_no_spikes() {
    let zig = vec![pos2(0.0, 0.0), pos2(100.0, 0.0), pos2(1.0, 0.5), pos2(50.0, 40.0)];
    assert_eq!(outline_shapes(zig.clone(), false, Stroke::new(1.0, Color32::WHITE)).len(), 3);
    let square = vec![pos2(0.0, 0.0), pos2(10.0, 0.0), pos2(10.0, 10.0), pos2(0.0, 10.0), pos2(0.0, 0.0)];
    assert_eq!(outline_shapes(square, true, Stroke::new(1.0, Color32::WHITE)).len(), 1);
    // every segment is still there, once, the closing one too
    for closed in [false, true] {
        let segs: usize = outline_shapes(zig.clone(), closed, Stroke::new(1.0, Color32::WHITE)).iter().map(|s| if let egui::Shape::Path(p) = s { p.points.len() - 1 } else { 0 }).sum();
        assert_eq!(segs, if closed { 4 } else { 3 });
    }
}

#[test]
fn hold_to_move_goes_straight() {
    // the four arrows of the pad, held: one axis each (0.0's signum is 1, and every arrow went diagonally)
    let mut w = Win::new();
    w.a.connect();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    (w.a.jog_hold, w.a.side_tab, w.a.dock_forced, w.a.dock_open) = (true, 2, true, true);
    let find = |w: &mut Win| {
        w.frame(vec![]);
        let shapes = w.frame(vec![]);
        shapes.len()
    };
    assert!(find(&mut w) > 0);
    // the pad's own arrows can't be told apart by words: press where the right arrow's cell is, found by its effect
    let mut seen = 0;
    for y in (560..800).step_by(12) {
        for x in (900..1200).step_by(16) {
            let pos = pos2(x as f32, y as f32);
            let button = |pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let n = w.a.laser.log_lines().len();
            w.frame(vec![egui::Event::PointerMoved(pos)]);
            w.frame(vec![button(true)]);
            let sent: Vec<String> = w.a.laser.log_lines().iter().skip(n).filter(|l| l.contains("$J=")).cloned().collect();
            if !w.a.jog_holding {
                w.frame(vec![egui::Event::PointerMoved(pos2(400.0, 60.0))]);
            }
            w.frame(vec![button(false)]);
            w.frame(vec![]);
            for l in sent.iter().filter(|l| l.contains("$J=") && !l.contains('Z')) {
                seen += 1;
                let axes = l.matches(['X', 'Y']).count();
                let zero = l.contains("X0 ") || l.contains("Y0 ") || l.contains("X0F") || l.contains("Y0F") || l.contains("X0Y") || l.contains("Y0.") || l.contains("X0.0");
                assert!(axes == 1 || zero, "{l}");
            }
            if w.a.job_running() || w.a.show_review || w.a.show_mdb {
                w.a.run(&w.ctx.clone(), "stop");
                (w.a.show_review, w.a.show_mdb) = (false, false);
            }
        }
    }
    assert!(seen > 0, "no arrow found");
}

#[test]
fn space_never_starts_a_paused_laser() {
    let mut w = Win::new();
    w.a.connect();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    w.a.prefs.skip_review = true;
    w.run("start");
    assert!(w.a.job_running(), "{}", w.a.status);
    w.key(Key::Space);
    assert_eq!(w.a.laser.job_state(), Job::Paused);
    w.key(Key::Space);
    assert_eq!(w.a.laser.job_state(), Job::Paused, "Space also pans the view");
    w.run("pause");
    assert_eq!(w.a.laser.job_state(), Job::Running, "the Resume button does");
    w.run("stop");
}

#[test]
fn a_cancelled_start_here_is_forgotten() {
    let mut w = Win::new();
    w.a.connect();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    w.run("simulate");
    w.a.sim_t = 40.0;
    w.run("starthere");
    assert!(w.a.show_review && w.a.resume_from.is_some(), "{}", w.a.status);
    w.key(Key::Escape);
    w.frame(vec![]);
    assert!(!w.a.show_review && w.a.resume_from.is_none(), "a later plain Start runs the whole job");
}

#[test]
fn a_repeated_frame_ends_with_a_sleep() {
    let mut w = Win::new();
    w.a.connect();
    for _ in 0..20 {
        w.frame(vec![]);
    }
    w.a.machine.frame_loop = true;
    w.run("frame");
    assert!(w.a.frame_next.is_some(), "{}", w.a.status);
    w.a.laser.interrupted = true; // what a sleep or a hidden tab sets
    w.frame(vec![]);
    assert!(w.a.frame_next.is_none());
}

#[test]
fn defaults_are_millimetres_in_inches_too() {
    let mut a = App::headless();
    let ctx = egui::Context::default();
    a.offset = "4".into(); // typed while in mm
    a.round = "7 mm".into();
    a.run(&ctx, "units");
    assert!(a.doc.inches);
    let near = |a: &App, t: &str, mm: f64| assert!((a.parse_mm(t).unwrap() - mm).abs() < 0.001, "{t}");
    for (t, mm) in [(&a.focus_t[0], -3.0), (&a.focus_t[1], 3.0), (&a.text.1, 20.0), (&a.qr.1, 30.0), (&a.offset, 4.0), (&a.round, 7.0)] {
        near(&a, t, mm);
    }
    assert_eq!(a.round, "7 mm", "a unit of its own stays");
    a.offset = "1".into(); // now an inch, and it stays one
    a.run(&ctx, "units");
    near(&a, &a.offset, MM_PER_IN);
    assert_eq!((a.focus_t[1].as_str(), a.qr.1.as_str()), ("3", "30"), "back as they were");
    // and a start in inches
    let b = App::with_settings(&|k| (k == "units").then(|| "in".into()));
    near(&b, &b.focus_t[1], 3.0);
    for (t, v) in [("0,5", Some(0.5)), ("12,75", Some(12.75)), ("0,125mm", Some(0.125)), ("2,5 + 1", Some(3.5)), ("1,500", None), ("1,500.5", None)] {
        assert_eq!(a.parse_mm(t), v, "{t}");
    }
}

#[test]
fn another_kind_of_laser_gets_a_plan_of_its_own() {
    let mut a = App::headless();
    let k = a.machine_key();
    a.device = M1_NET.into();
    assert_ne!(k, a.machine_key());
}

#[test]
fn a_text_moved_off_its_path_stays_there_at_start() {
    let mut a = App::headless();
    a.doc = Document::default();
    let path = a.doc.add(geom::make_polyline(&[pt(50.0, 50.0), pt(150.0, 50.0)], false), 0);
    a.sel = vec![path];
    (a.text.0, a.text2.3) = ("SN {n}".into(), true);
    a.place_text();
    let word = a.sel.clone();
    assert!(a.doc.find(word[0]).unwrap().text.as_ref().unwrap().path_id == path);
    a.doc.transform(&word, &Affine::translate(0.0, 40.0));
    let before = a.doc.bounds_of(&word);
    a.restamp_texts();
    let ids: Vec<i32> = a.doc.shapes.iter().filter(|s| s.text.is_some()).map(|s| s.id).collect();
    let after = a.doc.bounds_of(&ids);
    assert!((before.y0 - after.y0).abs() < 0.01 && (before.x0 - after.x0).abs() < 0.01, "{before:?} {after:?}");
    // the path moved away on its own: the text burns where it is shown
    a.doc.transform(&[path], &Affine::translate(30.0, -20.0));
    a.restamp_texts();
    let ids: Vec<i32> = a.doc.shapes.iter().filter(|s| s.text.is_some()).map(|s| s.id).collect();
    let after = a.doc.bounds_of(&ids);
    assert!((before.y0 - after.y0).abs() < 0.01 && (before.x0 - after.x0).abs() < 0.01, "{before:?} {after:?}");
}

#[test]
fn a_right_click_takes_what_is_under_it_and_a_delete_asks() {
    let mut w = Win::new();
    // (Material Library)
    w.a.presets = vec![Preset { name: "through".into(), material: "Birch".into(), ..serde_json::from_value(serde_json::json!({"name": "through", "mode": "Line", "speed": 10.0, "power": 80.0, "passes": 1, "interval": 0.1})).unwrap() }];
    w.a.ask_delete = Some(("Birch".into(), "matdel:0".into()));
    w.frame(vec![]);
    w.click("Cancel");
    assert!(w.a.ask_delete.is_none() && w.a.presets.len() == 1);
    w.a.ask_delete = Some(("Birch".into(), "matdel:0".into()));
    w.frame(vec![]);
    w.click("Delete");
    assert!(w.a.ask_delete.is_none() && w.a.presets.is_empty());
    // the canvas: with one shape picked, a right-click on another one picks that
    w.run("zoomext");
    let (a, b) = (w.a.doc.shapes[0].id, w.a.doc.shapes.last().unwrap().id);
    w.a.sel = vec![a];
    let node = w.a.doc.find(b).unwrap().contour.nodes[0].p;
    let pos = w.a.to_screen(node);
    let button = |pressed| egui::Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Default::default() };
    for e in [egui::Event::PointerMoved(pos), button(true), button(false)] {
        w.frame(vec![e]);
    }
    assert!(w.a.sel.contains(&b) && !w.a.sel.contains(&a), "{:?}", w.a.sel);
}

#[test]
fn a_long_error_is_shown_whole() {
    let mut w = Win::new();
    let long = format!("Couldn't connect: {}", "the port is held by another program; ".repeat(8));
    w.a.status = long.clone();
    w.frame(vec![]);
    let whole = |w: &mut Win| w.frame(vec![]).iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == long && t.galley.rows.len() > 1));
    assert!(whole(&mut w), "the card shows every word");
    w.a.msg_closed = long.clone();
    assert!(!whole(&mut w), "and goes when closed");
}

#[test]
fn the_port_moves_no_head_without_leave() {
    for c in ["home", "goto", "spot:0", "movehere", "rotarytest", "cfiledel:1", "start", "frame"] {
        assert!(drives(c), "{c}");
    }
    assert!(!drives("selall") && !drives("save"));
}

#[test]
fn the_everyday_keys_do_what_they_say() {
    let mut w = Win::new();
    let press = |w: &mut Win, key: Key, shift: bool| {
        let modifiers = egui::Modifiers { command: true, mac_cmd: cfg!(target_os = "macos"), ctrl: !cfg!(target_os = "macos"), shift, alt: false };
        w.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
        w.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }, egui::Event::ModifiersChanged(Default::default())]);
    };
    let n = w.a.doc.shapes.len();
    press(&mut w, Key::A, false);
    assert_eq!(w.a.sel.len(), n, "Select All");
    // the desktop tells copy, cut and paste as events of their own
    w.frame(vec![egui::Event::Copy]);
    assert_eq!(w.a.clip.len(), n, "Copy");
    let text = w.a.clip_text.clone();
    w.frame(vec![egui::Event::Paste(text.clone())]);
    assert_eq!(w.a.doc.shapes.len(), 2 * n, "Paste");
    press(&mut w, Key::Z, false);
    assert_eq!(w.a.doc.shapes.len(), n, "Undo");
    press(&mut w, Key::Z, true);
    assert_eq!(w.a.doc.shapes.len(), 2 * n, "Redo");
    press(&mut w, Key::A, false);
    w.frame(vec![egui::Event::Cut]);
    assert!(w.a.doc.shapes.is_empty(), "Cut");
    press(&mut w, Key::Z, false);
    press(&mut w, Key::A, false);
    w.key(Key::Delete);
    assert!(w.a.doc.shapes.is_empty(), "Delete");
    press(&mut w, Key::Z, false);
    assert_eq!(w.a.doc.shapes.len(), 2 * n);
    // the browser tells them as keys
    press(&mut w, Key::A, false);
    w.a.clip.clear();
    press(&mut w, Key::C, false);
    assert_eq!(w.a.clip.len(), 2 * n, "Ctrl+C as a key");
    press(&mut w, Key::X, false);
    assert!(w.a.doc.shapes.is_empty(), "Ctrl+X as a key");
    press(&mut w, Key::V, false);
    assert_eq!(w.a.doc.shapes.len(), 2 * n, "Ctrl+V as a key");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_save_key_saves() {
    let dir = std::env::temp_dir().join(format!("gburn-save-key-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut w = Win::new();
    w.a.file = Some(dir.join("a.gburn"));
    w.a.changed();
    let modifiers = egui::Modifiers { command: true, mac_cmd: cfg!(target_os = "macos"), ctrl: !cfg!(target_os = "macos"), ..Default::default() };
    w.frame(vec![egui::Event::Key { key: Key::S, physical_key: None, pressed: true, repeat: false, modifiers }]);
    w.frame(vec![]);
    assert!(dir.join("a.gburn").exists() && w.a.gen == w.a.saved_gen, "{}", w.a.status);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_frame_drawn_after_a_photo_burns() {
    let mut a = App::headless();
    a.load("photo.png", &png(60, 40), false);
    assert_eq!(a.doc.layers[a.layer].mode, Mode::Image);
    a.set_tool(Tool::Rect);
    a.press(pos2(300.0, 300.0), PointerButton::Primary, false);
    a.drag(pos2(400.0, 380.0), false);
    a.release(pos2(400.0, 380.0), false);
    let s = a.doc.shapes.last().unwrap();
    assert!(s.raster.is_none() && a.doc.layers[s.layer].mode != Mode::Image, "{}", a.status);
    assert!(a.job_problems().iter().all(|p| !p.contains("don't burn")), "{:?}", a.job_problems());
    // moved there by hand, or a picture moved off its layer: said above Start
    let (pic, frame, image) = (a.doc.shapes[0].id, a.doc.shapes[1].id, a.doc.shapes[0].layer);
    a.doc.find_mut(frame).unwrap().layer = image;
    assert!(a.job_problems().iter().any(|p| p.contains("outlines don't burn")));
    a.doc.find_mut(frame).unwrap().layer = 0;
    a.doc.find_mut(pic).unwrap().layer = 0;
    assert!(a.job_problems().iter().any(|p| p.contains("pictures don't burn")));
}

#[test]
fn a_layers_row_shows_its_power_whole() {
    let mut w = Win::new();
    let words = |w: &mut Win, t: &str| w.frame(vec![]).iter().any(|s| matches!(&s.shape, egui::Shape::Text(g) if g.galley.text() == t && !g.galley.elided));
    for n in [9usize, 12, 150] {
        // that many shapes on the first layer
        let s = w.a.doc.shapes.iter().find(|s| s.layer == 0).unwrap().clone();
        while w.a.doc.shapes.iter().filter(|s| s.layer == 0).count() < n {
            w.a.doc.add(s.contour.clone(), 0);
        }
        w.a.changed();
        w.frame(vec![]);
        assert!(words(&mut w, "Fill · 300 · 40%") || words(&mut w, "300 · 40%"), "{n} shapes");
    }
}
