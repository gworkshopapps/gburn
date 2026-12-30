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

/// the pointer's position went when the mouse left the drawing, and mm, Page and the colors slid along under it
#[test]
fn the_status_bars_buttons_stay_where_they_are() {
    let mut w = Win::new();
    w.a.sel.clear();
    let at = |w: &mut Win, x: f32, y: f32| {
        for _ in 0..3 {
            w.frame(vec![egui::Event::PointerMoved(pos2(x, y))]);
        }
        (w.a.cursor_mm.is_some(), w.find("mm"), w.find("Page 1"), w.find("Snap off"))
    };
    let on = at(&mut w, 500.0, 400.0);
    let off = at(&mut w, 1100.0, 400.0);
    assert!(on.0 && !off.0 && on.2.is_some(), "{on:?} {off:?}");
    assert_eq!((on.1, on.2, on.3), (off.1, off.2, off.3));
    w.run("selall");
    let sel = at(&mut w, 500.0, 400.0);
    assert_eq!((on.2, on.3), (sel.2, sel.3), "a selection's size moves nothing either");
}

/// egui stops the program at a texture larger than the graphics card takes (2048 here): long pictures are shown coarser
#[test]
fn a_picture_wider_than_a_texture_is_drawn() {
    let mut w = Win::new();
    w.a.load("long.png", &png(3000, 30), false);
    let id = w.a.sel[0];
    w.a.doc.find_mut(id).unwrap().raster = Some(gburn_core::raster::Raster::from_gray(3000, 30, &[90; 90000]));
    w.a.doc.transform(&[id], &Affine::scale(5.0, 5.0)); // 500 mm: 5000 cells at 0.1 mm
    w.a.changed();
    w.frame(vec![]);
    w.frame(vec![]);
    assert!(w.a.textures.contains_key(&id) && w.a.pic_preview.is_some());
}

/// #546: every picture came in 100 mm wide, whatever its file said
#[test]
fn a_picture_comes_in_at_the_size_in_its_file() {
    // 300 DPI in the file: a pHYs chunk (11811 px a metre) after the header, with its checksum
    let dpi300 = |w, h| {
        let mut p = png(w, h);
        p.splice(33..33, *b"\0\0\0\x09pHYs\0\0\x2e\x23\0\0\x2e\x23\x01\x78\xa5\x3f\x76");
        p
    };
    for import in [false, true] {
        let mut a = App::headless();
        let bed = a.doc.bed; // 600 x 400, the machine's: an opened picture is a new design on it
        a.center = pt(bed[0] / 2.0, bed[1] / 2.0);
        a.view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0));
        a.scale = 4.0;
        let mut size = |f: &[u8]| {
            a.load("p.png", f, import);
            let b = a.doc.bounds_of(&a.sel);
            assert!((b.x0 + b.x1 - bed[0]).abs() < 0.01 && (b.y0 + b.y1 - bed[1]).abs() < 0.01, "in the middle: {b:?}");
            let (p, q) = (a.to_screen(pt(b.x0, b.y0)), a.to_screen(pt(b.x1, b.y1)));
            assert!(a.view.contains(p) && a.view.contains(q), "in view: {p:?} {q:?}");
            let px = a.doc.find(a.sel[0]).unwrap().raster.as_ref().unwrap().w;
            (b.w(), b.h(), a.status.clone(), px)
        };
        let near = |a: f64, b: f64| (a - b).abs() < 0.05;
        let (w, h, s, _) = size(&dpi300(600, 300));
        assert!(near(w, 50.8) && near(h, 25.4) && s.contains("size in its file, 50.8 mm × 25.4 mm"), "{w} {h} {s}");
        // more pixels than are kept: still its own size
        let (w, h, _, px) = size(&dpi300(3000, 1500));
        assert!(near(w, 254.0) && near(h, 127.0) && px == 2540, "{w} {h} {px}"); // as fine as a 0.1 mm scan
        // larger than the bed: 100 mm wide, or as tall as the bed, and it says so
        let (w, h, s, _) = size(&dpi300(7200, 3600));
        assert!(near(w, 100.0) && near(h, 50.0) && s.contains("larger than the bed"), "{w} {h} {s}");
        let (w, h, ..) = size(&dpi300(600, 6000));
        assert!(near(w, 40.0) && near(h, 400.0), "{w} {h}");
        // no DPI in the file: as before
        let (w, h, ..) = size(&png(600, 300));
        assert!(near(w, 100.0) && near(h, 50.0), "{w} {h}");
    }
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

#[test]
fn none_saved_yet_is_said_only_when_the_account_said_it() {
    let mut w = Win::new();
    w.a.designs_open = true;
    // offline: nothing has been answered
    w.a.cloud.error = "No connection".into();
    assert!(w.find("No designs saved yet: File › Save to Account.").is_none());
    let lost = "The list could not be loaded. Nothing is lost: close this window and try again when you are online.";
    let shown = |w: &mut Win, t: &str| w.frame(vec![]).iter().any(|s| matches!(&s.shape, egui::Shape::Text(g) if g.galley.text() == t));
    assert!(shown(&mut w, lost));
    // the account answered: really none
    (w.a.cloud.error, w.a.cloud.listed) = (String::new(), true);
    assert!(shown(&mut w, "No designs saved yet: File › Save to Account.") && !shown(&mut w, lost));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_frame_on_a_port_that_never_answers_says_why() {
    let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut w = Win::new();
    w.a.laser.connect_tcp(&lis.local_addr().unwrap().to_string()).unwrap();
    for cmd in ["frame", "home", "start", "frameburn"] {
        w.run(cmd);
        assert_eq!(w.a.status, laser::UNHEARD, "{cmd}");
        assert!(!w.a.job_running() && !w.a.laser.moving() && !w.a.show_review, "{cmd}");
    }
}

/// a wavy outline, no two the same (copies share their work and are nested in no time)
fn blob(k: usize, x: f64, y: f64) -> gburn_core::Contour {
    let at = |t: f64| 9.0 + 0.05 * k as f64 + 2.0 * (t * (3 + k % 4) as f64).sin();
    geom::make_polyline(&(0..120).map(|i| i as f64 * std::f64::consts::TAU / 120.0).map(|t| pt(x + at(t) * t.cos(), y + at(t) * t.sin())).collect::<Vec<_>>(), true)
}

/// ticket #515: Nest by Shape froze the window for minutes. It goes on frame by frame, shows how far it is, and Cancel works
#[test]
fn nesting_by_shape_never_holds_the_window_and_can_be_cancelled() {
    let mut w = Win::new();
    w.a.doc.shapes.clear();
    w.a.doc.bed = [300.0, 200.0];
    for k in 0..40 {
        w.a.doc.add(blob(k, 500.0 + 30.0 * k as f64, 0.0), 0);
    }
    w.a.changed();
    let before = w.a.doc.clone();
    w.run("nestshape");
    assert!(w.a.nesting.is_some() && w.a.doc == before, "one frame doesn't do it all");
    assert!(w.find("Nesting").is_some());
    w.key(Key::Delete);
    assert_eq!(w.a.doc, before, "the drawing is left alone meanwhile");
    w.click("Cancel");
    assert!(w.a.nesting.is_none() && w.a.doc == before && w.a.undo.is_empty(), "{}", w.a.status);
    w.run("nestshape");
    let (mut slowest, mut frames) = (0.0f64, 0);
    while w.a.nesting.is_some() {
        let t = laser::clock();
        w.frame(vec![]);
        (slowest, frames) = (slowest.max(laser::clock() - t), frames + 1);
        assert!(w.ctx.has_requested_repaint(), "the next frame comes by itself, also after the last bit");
        assert!(frames < 5000, "{:?}", w.a.status);
    }
    assert!(slowest < 1.0, "a frame of {slowest:.2} s (25 ms of nesting, the rest is drawing on a busy computer)");
    assert_eq!(w.a.status, "40 parts nested by their shapes");
    let b = w.a.doc.bounds();
    assert!(b.x0 > 2.9 && b.y0 > 2.9 && b.x1 < 297.1 && b.y1 < 197.1, "{b:?}");
    w.run("undo");
    assert_eq!(w.a.doc.shapes, before.shapes, "one step back");
    // a new design while it runs
    w.a.run(&w.ctx.clone(), "nestshape");
    w.a.doc.shapes.pop();
    w.a.changed();
    w.frame(vec![]);
    assert!(w.a.nesting.is_none() && w.a.doc.shapes.len() == 39 && w.a.status.starts_with("Nesting stopped"), "{}", w.a.status);
}

#[test]
fn nesting_keeps_holes_in_their_parts_and_says_what_does_not_fit() {
    let mut a = App::headless();
    let ctx = egui::Context::default();
    a.doc.bed = [300.0, 200.0];
    let fresh = a.doc.clone();
    let done = |a: &mut App, cmd: &str| {
        a.run(&ctx, cmd);
        a.nest_tick(60.0);
        assert!(a.nesting.is_none());
    };
    let on_bed = |b: gburn_core::Rect| b.x0 > 0.0 && b.y0 > 0.0 && b.x1 < 300.0 && b.y1 < 200.0;
    for cmd in ["nest", "nestshape", "nestsheets"] {
        a.doc = fresh.clone();
        a.doc.shapes.clear();
        // five plates with a hole and an engraved line, none grouped; a word of two letters, grouped
        let plates: Vec<[i32; 3]> = (0..5).map(|k| {
            let x = 400.0 + 90.0 * k as f64;
            [geom::make_rect(x, 0.0, x + 80.0, 50.0), geom::make_rect(x + 10.0, 10.0, x + 20.0, 20.0), geom::make_polyline(&[pt(x + 30.0, 30.0), pt(x + 60.0, 30.0)], false)].map(|c| a.doc.add(c, 0))
        }).collect();
        let word = [a.doc.add(geom::make_rect(0.0, 900.0, 10.0, 920.0), 0), a.doc.add(geom::make_rect(15.0, 900.0, 25.0, 920.0), 0)];
        a.doc.group(&word);
        a.sel.clear();
        done(&mut a, cmd);
        for [p, h, l] in &plates {
            let (p, h, l) = (a.doc.bounds_of(&[*p]), a.doc.bounds_of(&[*h]), a.doc.bounds_of(&[*l]));
            assert!(on_bed(p) && p.contains(&h) && p.contains(&l), "{cmd}: {p:?} {h:?} ({})", a.status);
        }
        let all: Vec<gburn_core::Rect> = plates.iter().map(|p| a.doc.bounds_of(p)).chain([a.doc.bounds_of(&word)]).collect();
        for (i, p) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|q| p.x1 < q.x0 || q.x1 < p.x0 || p.y1 < q.y0 || q.y1 < p.y0), "{cmd}: {i} lies on another: {all:?}");
        }
        // a lone straight line is a part too
        a.doc.shapes.clear();
        let line = a.doc.add(geom::make_polyline(&[pt(500.0, 7.0), pt(560.0, 7.0)], false), 0);
        a.doc.add(geom::make_rect(700.0, 0.0, 740.0, 30.0), 0);
        a.sel.clear();
        done(&mut a, cmd);
        assert!(on_bed(a.doc.bounds_of(&[line])) && on_bed(a.doc.bounds()), "{cmd}: {} {:?}", a.status, a.doc.bounds());
        // one part larger than the bed: it waits beside it, the rest is nested
        a.doc.shapes.clear();
        let big = a.doc.add(geom::make_rect(0.0, 0.0, 900.0, 700.0), 0);
        let small: Vec<i32> = (0..3).map(|k| a.doc.add(geom::make_rect(2000.0, 100.0 * k as f64, 2040.0, 100.0 * k as f64 + 30.0), 0)).collect();
        a.sel = [vec![big], small.clone()].concat();
        done(&mut a, cmd);
        assert!(a.doc.bounds_of(&[big]).x0 > 300.0 && small.iter().all(|i| on_bed(a.doc.bounds_of(&[*i]))), "{cmd}");
        assert_eq!(a.status, "3 parts nested; didn't fit: 1 (now to the right of the bed)", "{cmd}");
        // nothing fits: nothing moves
        a.sel = vec![big];
        let (before, steps) = (a.doc.clone(), a.undo.len());
        done(&mut a, cmd);
        assert!(a.doc == before && a.undo.len() == steps && a.status.starts_with("Not nested: no part fits the bed"), "{cmd}: {}", a.status);
        // a sheet drawn round everything: said, not silently one part
        a.doc.shapes.clear();
        a.doc.add(geom::make_rect(0.0, 0.0, 200.0, 150.0), 0);
        a.doc.add(geom::make_rect(20.0, 20.0, 60.0, 50.0), 0);
        a.sel.clear();
        done(&mut a, cmd);
        assert!(a.status.starts_with("One part"), "{cmd}: {}", a.status);
    }
    // five big plates, two a page
    a.doc = fresh.clone();
    a.doc.shapes.clear();
    for k in 0..5 {
        a.doc.add(geom::make_rect(500.0 * k as f64, 0.0, 500.0 * k as f64 + 140.0, 150.0), 0);
        a.doc.add(geom::make_rect(500.0 * k as f64 + 50.0, 50.0, 500.0 * k as f64 + 80.0, 80.0), 0);
    }
    a.changed();
    let before = a.doc.clone();
    a.sel.clear();
    done(&mut a, "nestsheets");
    assert_eq!((a.doc.page_count(), a.status.as_str()), (3, "Nested over 3 pages"));
    for (page, n) in [(0, 4), (1, 4), (2, 2)] {
        a.doc.switch_page(page);
        assert_eq!(a.doc.shapes.len(), n);
        assert!(on_bed(a.doc.bounds()), "page {page}");
    }
    a.run(&ctx, "undo");
    assert_eq!(a.doc.shapes, before.shapes, "one step back");
}

/// the click-through of December 26, 2026: Simplify put a whole design on its first shape's layer, so engraving was cut
#[test]
fn cleaning_up_keeps_every_shape_on_its_layer_and_in_its_group() {
    let mut a = App::headless();
    let ctx = egui::Context::default();
    let fresh = a.doc.clone();
    for (cmd, want) in [("simplify:fine", 5), ("simplify:medium", 5), ("simplify:coarse", 5), ("smoothcurves", 5), ("optimize", 5), ("smooth", 5), ("closetol", 5), ("close", 5), ("join", 4), ("weld", 4)] {
        a.doc = fresh.clone();
        a.doc.shapes.clear();
        for l in 0..3 {
            let y = l as f64 * 100.0 + 50.0;
            a.doc.add(geom::make_polyline(&[pt(10.0, y), pt(30.0, y), pt(30.0, y + 10.0)], false), l);
            a.doc.add(geom::make_polyline(&[pt(30.02, y + 10.0), pt(10.0, y + 10.0)], false), l);
            let g = [a.doc.add(geom::make_rect(50.0, y, 80.0, y + 20.0), l), a.doc.add(geom::make_rect(70.0, y + 5.0, 100.0, y + 30.0), l)];
            a.doc.group(&g);
            a.doc.add(blob(l, 130.0, y), l);
        }
        a.sel = a.doc.shapes.iter().map(|s| s.id).collect();
        a.run(&ctx, cmd);
        for l in 0..3 {
            let on: Vec<&gburn_core::Shape> = a.doc.shapes.iter().filter(|s| s.layer == l).collect();
            assert_eq!(on.len(), want, "{cmd}, layer {l}: {}", a.status);
            assert_eq!(on.iter().filter(|s| s.group != 0).count(), if cmd == "weld" { 0 } else { 2 }, "{cmd}");
            let y = l as f64 * 100.0;
            assert!(on.iter().all(|s| bounds(&s.contour).y0 > y + 30.0 && bounds(&s.contour).y1 < y + 100.0), "{cmd}: its own shapes");
        }
        assert_eq!(a.sel.len(), a.doc.shapes.len(), "{cmd}");
    }
    // Offset Shapes, all together, the originals gone
    a.doc = fresh;
    a.doc.shapes.clear();
    a.sel = (0..3).map(|l| a.doc.add(geom::make_rect(0.0, 50.0 * l as f64, 40.0, 50.0 * l as f64 + 30.0), 2 - l)).collect();
    (a.offset, a.offset_opts) = ("2".into(), [false, true, true, true]);
    a.offset_shapes();
    assert_eq!(a.doc.shapes.iter().map(|s| s.layer).collect::<Vec<_>>(), [2, 1, 0]);
}

#[test]
fn the_view_follows_a_design_moved_across_the_bed() {
    let mut w = Win::new();
    w.a.doc.bed = [600.0, 400.0];
    for cmd in ["center", "bedpos:1,1", "bedpos:0,0", "fitbed"] {
        let small = gburn_core::Rect { x0: 100.0, y0: 70.0, x1: 200.0, y1: 170.0 };
        w.a.sel = w.a.doc.shapes.iter().map(|s| s.id).collect();
        w.a.zoom_to(small);
        w.run(cmd);
        let b = w.a.doc.bounds_of(&w.a.sel);
        let (p, q) = (w.a.to_screen(pt(b.x0, b.y0)), w.a.to_screen(pt(b.x1, b.y1)));
        assert!(w.a.view.contains(p) && w.a.view.contains(q), "{cmd}: {p:?} {q:?} in {:?}", w.a.view);
    }
}

#[test]
fn request_a_change_opens_with_its_type() {
    let mut w = Win::new();
    w.run("idea");
    assert!(w.find("Request a change").is_some() && w.find("Feature or change").is_some());
}

/// ticket #515, the person's own case: pairs of eighth notes with a hole each, from a LightBurn file, thrown about on the bed
#[test]
fn notes_from_a_lightburn_file_hook_into_each_other() {
    let ring = |cx: f64, cy: f64, r: f64, from: f64| (0..=40).map(move |k| (from + (450.0 - from) * k as f64 / 40.0).to_radians()).map(move |a| pt(cx + r * a.cos(), cy + r * a.sin()));
    let mut note = vec![pt(0.0, 0.0), pt(6.5, -49.4)];
    note.extend(ring(64.8, -54.7, 11.3, 152.0));
    note.extend([pt(18.6, -43.4), pt(12.1, -6.0)]);
    note.extend(ring(59.9, -11.3, 11.3, 152.0));
    let mut a = App::headless();
    a.doc.shapes.clear();
    a.doc.bed = [406.0, 406.0];
    for k in 0..40 {
        let m = Affine::translate(37.0 * (k % 9) as f64, 200.0 - 23.0 * (k % 7) as f64).then(&Affine::rotate([0.0, 180.0, 0.0, 90.0][k % 4] * std::f64::consts::PI / 180.0));
        a.doc.add(transformed(&geom::make_polyline(&note, true), &m), 0);
        a.doc.add(transformed(&geom::make_ellipse(6.5, -6.5, 3.0, 3.0), &m), 0);
    }
    let file = a.doc.export_lbrn2();
    a.doc.shapes.clear();
    a.doc.import_bytes("lbrn2", file.as_bytes()).unwrap();
    // (they lie on each other in the file, as they do when thrown about: each hole belongs to its own note)
    let ids: Vec<i32> = a.doc.shapes.iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 80);
    a.doc.shapes.iter_mut().enumerate().for_each(|(i, s)| s.group = i as i32 / 2 + 1);
    a.changed();
    let ctx = egui::Context::default();
    a.run(&ctx, "nest");
    assert!(a.status.contains("Tighter: Arrange › Nest › Nest by Shape"), "{}", a.status);
    a.run(&ctx, "undo");
    a.sel.clear();
    a.run(&ctx, "nestshape");
    a.nest_tick(300.0);
    let on = a.doc.shapes.iter().filter(|s| s.contour.nodes.len() > 20).filter(|s| { let b = bounds(&s.contour); b.x0 > 2.9 && b.y0 > 2.9 && b.x1 < 403.1 && b.y1 < 403.1 }).count();
    assert!(on >= 38, "{on} notes on the bed: {}", a.status);
    for g in a.doc.shapes.chunks(2) {
        assert!(bounds(&g[0].contour).contains(&bounds(&g[1].contour)), "the hole goes with its note");
    }
}

#[test]
fn the_exported_file_carries_the_name_it_was_saved_under() {
    let mut a = App::headless();
    a.name = "Untitled".into();
    a.ensure_plan();
    a.name = "final".into(); // Save As, once the job was worked out
    a.ensure_plan();
    assert!(a.plan.as_ref().unwrap().2[0].ends_with("final"), "{}", a.plan.as_ref().unwrap().2[0]);
}
