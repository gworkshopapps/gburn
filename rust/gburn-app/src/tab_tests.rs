//! A browser tab that closes while it feeds the laser (December 30, 2026).
use super::review_1230_tests::Hand;
use super::*;

fn app(dynamic: bool) -> App {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    a.doc = Document::default();
    a.doc.layers = vec![gburn_core::Layer::new("Cut", [255, 0, 0], Mode::Line, 10.0, 90.0)];
    a.doc.add(geom::make_rect(10.0, 10.0, 60.0, 60.0), 0);
    (a.layer, a.sub, a.sel) = (0, 0, Vec::new());
    (a.machine.dynamic, a.machine.s_max, a.tab_feeds) = (dynamic, 0.0, true);
    a.changed();
    a
}
fn set(a: &mut App, laser_mode: u8) -> Hand {
    let mut h = Hand::on(&mut a.laser);
    h.grbl(&mut a.laser, 1000);
    if laser_mode == 0 {
        h.say(&mut a.laser, "$32=0\r\n");
    }
    h
}
fn run(a: &mut App, h: &mut Hand) {
    a.run(&egui::Context::default(), "start");
    if a.show_review {
        a.run(&egui::Context::default(), "reviewgo");
    }
    assert_eq!(a.laser.job_state(), Job::Running, "{}", a.status);
    h.turn(&mut a.laser, 3);
    h.say(&mut a.laser, "ok\r\nok\r\nok\r\n<Run|MPos:20.000,10.000,0.000|FS:600,900>\r\n");
    h.raw.clear();
}

#[test]
fn a_tab_about_to_close_pauses_the_job_asks_and_resets_the_laser_as_it_goes() {
    let mut a = app(true);
    let mut h = set(&mut a, 1);
    assert!(!a.laser.page_leaving(0.1), "an idle laser asks nothing");
    a.laser.page_gone(0.1);
    h.turn(&mut a.laser, 2);
    assert!(!h.raw.contains(&0x18), "an idle laser is left alone");
    run(&mut a, &mut h);
    assert!(a.laser.page_leaving(0.5));
    assert_eq!(a.laser.job_state(), Job::Paused);
    h.turn(&mut a.laser, 2);
    assert!(h.raw.contains(&b'!') && !h.raw.contains(&0x18), "{:?}", h.raw);
    assert!(a.laser.alert.as_ref().is_some_and(|s| s.contains("Resume")));
    a.laser.page_gone(0.6);
    h.turn(&mut a.laser, 2);
    assert!(h.raw.contains(&0x18), "the page went: a reset");
}

#[test]
fn where_a_pause_leaves_the_beam_on_the_job_is_stopped_before_the_browser_asks() {
    let mut a = app(true);
    let mut h = set(&mut a, 0);
    run(&mut a, &mut h);
    assert!(a.laser.page_leaving(0.5));
    h.turn(&mut a.laser, 2);
    assert!(h.raw.contains(&0x18), "$32=0: a feed hold keeps the beam on");
}

#[test]
fn a_beam_typed_on_in_the_console_and_a_frame_stop_too_but_the_end_of_a_job_runs_out() {
    let mut a = app(true);
    let mut h = set(&mut a, 1);
    h.say(&mut a.laser, "<Idle|MPos:0.000,0.000,0.000|FS:0,300>\r\n"); // M3 S300 G1 typed
    assert!(a.laser.page_leaving(0.5));
    h.turn(&mut a.laser, 2);
    assert!(h.raw.contains(&0x18));

    let mut a = app(true);
    let mut h = set(&mut a, 1);
    a.machine.frame_power = 2.0;
    a.run(&egui::Context::default(), "frame");
    h.turn(&mut a.laser, 2);
    assert!(a.laser.page_leaving(0.5), "a frame with a beam: {}", a.status);
    h.turn(&mut a.laser, 2);
    assert!(h.raw.contains(&0x18));

    let mut a = app(true);
    let mut h = set(&mut a, 1);
    a.laser.job = Job::Done;
    h.say(&mut a.laser, "<Run|MPos:20.000,10.000,0.000|FS:600,900>\r\n");
    assert!(!a.laser.page_leaving(0.5), "the laser has the whole job, its M5 too");
}

#[test]
fn the_start_card_warns_when_the_beam_can_outlive_the_tab_also_when_settings_skip_it() {
    let ctx = egui::Context::default();
    let cards = |a: &mut App, mode: u8| {
        let _h = set(a, mode);
        assert!(a.prefs.skip_review);
        a.run(&ctx, "start");
        a.show_review
    };
    assert!(!cards(&mut app(true), 1), "M4 in laser mode: off when the lines stop");
    assert!(cards(&mut app(false), 1), "M3");
    assert!(cards(&mut app(true), 0), "$32=0");
    let mut a = app(true);
    a.doc.layers[0].constant_power = true;
    a.changed();
    assert!(cards(&mut a, 1), "one layer in M3");
    let mut a = app(true);
    a.doc.layers[0].dot_ms = 50.0;
    a.doc.layers[0].dot_mm = 2.0;
    a.changed();
    assert!(cards(&mut a, 1), "dots switch on with M3 and wait there");
    let mut a = app(false);
    a.tab_feeds = false;
    assert!(!cards(&mut a, 1), "the desktop app stops the laser itself");
    let mut a = app(false);
    let _h = set(&mut a, 1);
    let on = |a: &App, l: &str| a.laser.beam_outlives([l].into_iter());
    assert!(on(&a, "N10 G1 X5 m03 S10") && on(&a, "M3S5") && on(&a, "M106 S9") && !on(&a, "M30") && !on(&a, "M4 S100"));
    a.laser.marlin = true;
    assert!(on(&a, "G1 X5"), "Marlin keeps the last inline power");
}
