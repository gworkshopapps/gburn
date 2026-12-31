//! Full review of December 30, 2026: each test shows one fault that was found and fixed (some in 0.4.58, the rest in 0.4.61).

use super::*;
use crate::{galvo_link, k40_link, ruida_link};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::rc::Rc;

/// a controller worked by hand: the test reads what came and says what it answers
struct Hand {
    c: std::net::TcpStream,
    /// every byte received
    raw: Vec<u8>,
    held: Vec<u8>,
    lines: Vec<String>,
    t: f64,
    /// lines answered
    done: usize,
}
impl Hand {
    fn on(l: &mut Laser) -> Hand {
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.connect_tcp(&lis.local_addr().unwrap().to_string()).unwrap();
        let c = lis.accept().unwrap().0;
        c.set_nonblocking(true).unwrap();
        let mut h = Hand { c, raw: vec![], held: vec![], lines: vec![], t: 0.0, done: 0 };
        h.turn(l, 4);
        h
    }
    fn hear(&mut self) {
        let mut b = [0; 65536];
        while let Ok(n @ 1..) = self.c.read(&mut b) {
            self.raw.extend(&b[..n]);
            for &c in &b[..n] {
                match c {
                    b'?' if self.held.is_empty() => {}
                    b'!' | b'~' | 0x18 | 0x80.. => {}
                    b'\n' => self.lines.push(String::from_utf8_lossy(&std::mem::take(&mut self.held)).into_owned()),
                    c => self.held.push(c),
                }
            }
        }
    }
    fn turn(&mut self, l: &mut Laser, n: usize) {
        for _ in 0..n {
            self.t += 0.02;
            l.tick(self.t, 0.02);
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.hear();
        }
    }
    fn say(&mut self, l: &mut Laser, s: &str) {
        self.c.write_all(s.as_bytes()).unwrap();
        self.turn(l, 2);
    }
    /// answer the next line that waits ("ok")
    fn ok(&mut self, l: &mut Laser) {
        self.done += 1;
        self.say(l, "ok\r\n");
    }
    /// GRBL's hello, idle at 0,0, with this $30
    fn grbl(&mut self, l: &mut Laser, s: u32) {
        self.say(l, &format!("Grbl 1.1h ['$' for help]\r\n<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n$30={s}\r\n$32=1\r\nok\r\n"));
        self.turn(l, 3);
        self.say(l, &format!("$30={s}\r\n$32=1\r\nok\r\n"));
        (self.lines, self.raw, self.done) = (vec![], vec![], 0);
    }
}
fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}
fn ring(n: usize) -> Vec<Pt> {
    (0..n).map(|i| pt(150.0 + 50.0 * (i as f64 * 0.3).cos(), 150.0 + 50.0 * (i as f64 * 0.3).sin())).collect()
}

// ---- GRBL: the power scale -------------------------------------------------------------------------------------

#[test]
fn a_refused_dollar_30_from_the_settings_box_is_believed() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 255);
    assert!(l.write_setting(30, 1000.0));
    h.say(&mut l, "error:8\r\n"); // GRBL refuses $n= unless it stands idle (a frame, a jog, homing)
    assert_eq!(l.s_max, 255.0, "the controller still has 255: every power goes out 4 times too high");
}

// ---- GRBL: frame -------------------------------------------------------------------------------------------------

#[test]
fn a_jog_during_a_powered_outline_frame_loses_the_beam_off_line() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    let pts = ring(20);
    let all = 3 + pts.len() + 2; // M5 G21 G90, the points, M3 S, M5 S0
    l.frame_path(&pts, 6000.0, 20.0, None);
    h.turn(&mut l, 2);
    while h.lines.len() < all - 5 {
        h.ok(&mut l);
    }
    l.jog(10.0, 0.0, 6000.0); // an arrow of the jog pad (live while a frame runs)
    h.turn(&mut l, 2);
    while h.done < h.lines.len() {
        if h.lines[h.done].starts_with("$J") {
            h.done += 1;
            h.say(&mut l, "error:8\r\n"); // GRBL takes no jog while it runs G-code
        } else {
            h.ok(&mut l);
        }
    }
    h.turn(&mut l, 20);
    let on = h.lines.iter().position(|s| s.starts_with("M3")).unwrap();
    let off = h.lines[on..].iter().any(|s| s.starts_with("M5")) || h.raw.contains(&0x18);
    assert!(off, "beam on (M3 S20) and never off; last lines {:?}, alert {:?}, moving {}", &h.lines[h.lines.len() - 4..], l.alert, l.moving());
}

#[test]
fn a_job_started_during_a_frame_overflows_the_buffer_in_synchronous_transfer() {
    for sync in [false, true] {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    l.frame_path(&ring(40), 6000.0, 0.0, None);
    h.turn(&mut l, 2);
    l.sync = sync; // Machine Settings › Transfer: synchronous (`start` sets it)
    let job: Vec<String> = (0..30).map(|i| format!("G1 X{i}.5 Y{i}.5 S500")).collect();
    l.start(&job, h.t);
    let mut most = 0;
    for _ in 0..12 {
        h.turn(&mut l, 1);
        most = most.max(h.lines[h.done..].iter().map(|s| s.len() + 1).sum::<usize>());
        h.ok(&mut l);
    }
    assert!(most <= 128, "synchronous {sync}: {most} bytes waited in GRBL's 128-byte buffer");
    }
}

#[test]
fn an_xtool_f1_frame_is_sent_all_at_once_past_its_buffer() {
    let mut l = Laser::default();
    (l.xtool, l.f1) = (true, true);
    let mut h = Hand::on(&mut l);
    l.frame_path(&ring(20), 6000.0, 20.0, None);
    h.turn(&mut l, 3);
    let waits = h.lines.iter().map(|s| s.len() + 1).sum::<usize>();
    assert!(waits <= 127, "{waits} bytes unanswered, the closing G0 S0 among the last; GBurn's jobs keep to 127 there");
}

// ---- a job said to be done / going on that isn't ------------------------------------------------------------------

#[test]
fn a_refused_line_answered_after_pause_is_forgotten_and_resume_skips_part_of_the_job() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    let job: Vec<String> = (0..9000).map(|i| format!("G1 X{i} S500")).collect();
    l.start(&job, h.t);
    h.turn(&mut l, 3);
    (0..10).for_each(|_| h.ok(&mut l));
    l.pause();
    h.done += 1;
    h.say(&mut l, "error:2\r\n"); // was on its way when Pause was pressed
    let state = l.job_state();
    l.resume();
    for _ in 0..40 {
        h.ok(&mut l);
    }
    let xs: Vec<usize> = h.lines.iter().filter_map(|s| s.strip_prefix("G1X")?.split('S').next()?.parse().ok()).collect();
    let gap = xs.windows(2).find(|w| w[1] != w[0] + 1);
    assert!(gap.is_none(), "after the error the job was {state:?}; Resume went from X{} straight to X{} with the beam on, now {:?}", gap.unwrap()[0], gap.unwrap()[1], l.job_state());
}

#[test]
fn a_start_right_after_home_is_done_one_line_too_early() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    l.home();
    h.turn(&mut l, 2);
    l.start(&strings(&["G21", "G90", "M3 S0", "G0 X5 Y5", "G1 X90 F60 S800", "M5"]), h.t);
    h.turn(&mut l, 2);
    (0..6).for_each(|_| h.ok(&mut l)); // $H and the first five: the cut is only planned, M5 waits for it to end
    assert_eq!(h.lines.last().map(String::as_str), Some("M5"));
    assert_ne!(l.job_state(), Job::Done, "\"Job done\" (Pause is dead from here) while the 90 s cut burns; {:?} of the lines counted", l.progress());
}

#[test]
fn an_xtool_s1_job_after_a_frame_is_done_before_the_laser_has_taken_a_line() {
    let mut l = Laser::default();
    l.xtool = true;
    let mut h = Hand::on(&mut l);
    h.say(&mut l, "MPos:1.0,1.0,0.0,0.0\r\nok\r\n");
    (h.lines, h.done) = (vec![], 0);
    l.frame_path(&ring(60), 6000.0, 0.0, None);
    h.turn(&mut l, 1);
    let framed = h.lines.len();
    let job: Vec<String> = (0..40).map(|i| format!("G1 X{i} S500 F600")).collect();
    l.start(&job, h.t);
    h.turn(&mut l, 2);
    (0..framed.saturating_sub(5)).for_each(|_| h.ok(&mut l)); // the frame's own answers, and not even all of them
    let sent = h.lines.iter().filter(|s| s.ends_with("S500 F600")).count();
    assert!(l.job_state() == Job::Running && sent <= 1, "{:?}, {sent} job lines sent at once to a laser that takes one at a time, none answered", l.job_state());
}

#[test]
fn a_marlin_that_answers_ok_with_its_buffer_state_never_gets_a_second_line() {
    let mut l = Laser::default();
    l.marlin = true; l.sync = true;
    let mut h = Hand::on(&mut l);
    h.say(&mut l, "ok P15 B3\n");
    l.start(&strings(&["G21", "G90", "M3 I S0", "G1 X5 S100 F600", "M5"]), h.t);
    for _ in 0..12 {
        h.say(&mut l, "ok P15 B3\n"); // ADVANCED_OK
    }
    assert_eq!(l.job_state(), Job::Done, "{:?}", l.progress());
}

#[test]
fn an_xtool_s1_that_goes_silent_mid_job_is_never_noticed() {
    let mut l = Laser::default();
    l.xtool = true;
    let mut h = Hand::on(&mut l);
    l.start(&strings(&["M4", "M15 S1", "G1 X5 S500 F600", "M5"]), h.t);
    h.turn(&mut l, 2);
    h.ok(&mut l);
    l.alert = None;
    h.t += 600.0;
    h.turn(&mut l, 3);
    assert!(l.job_state() == Job::Failed || l.alert.is_some(), "10 minutes without a word: {:?}, nothing said", l.job_state());
}

#[test]
fn a_controller_that_reports_in_inches_puts_the_head_in_the_wrong_place() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    h.say(&mut l, "$13=1\r\n<Idle|MPos:7.874,3.937,0.000|FS:0,0>\r\n");
    let (x, y) = l.pos_mm();
    assert!((x - 200.0).abs() < 0.1 && (y - 100.0).abs() < 0.1, "the head stands at 200, 100 mm; GBurn says {x}, {y} (Frame, Go to and Start from use it)");
}

// ---- the window goes ----------------------------------------------------------------------------------------------

#[test]
fn a_crash_of_the_window_mid_job_sends_the_laser_nothing() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    l.start(&(0..500).map(|i| if i == 0 { "M3 S800".into() } else { format!("G1 X{i} F600") }).collect::<Vec<_>>(), h.t);
    h.turn(&mut l, 3);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _app_goes_with_it = l;
        panic!("a fault while drawing");
    }));
    assert!(r.is_err());
    std::thread::sleep(std::time::Duration::from_millis(100));
    h.hear();
    assert!(h.raw.contains(&0x18), "no reset, no M5: the board burns what it holds, then stands still in M3 S800");
}

// ---- the app ------------------------------------------------------------------------------------------------------

#[test]
fn a_looping_frame_starts_again_by_itself_after_the_job() {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    let ctx = egui::Context::default();
    (a.device, a.machine.controller) = ("Simulated laser".into(), 0);
    a.doc = Document::default();
    a.doc.add(geom::make_rect(20.0, 20.0, 320.0, 220.0), 0); // the lap takes a while
    a.doc.layers[0].speed = 5000.0;
    (a.machine.frame_loop, a.machine.frame_power, a.machine.rapid) = (true, 5.0, 50.0);
    a.changed();
    a.connect();
    let turn = |a: &mut App| {
        a.t_now += 0.05;
        let t = a.t_now;
        a.laser_frame(&ctx, t, 0.05);
    };
    (0..5).for_each(|_| turn(&mut a));
    a.run(&ctx, "frame");
    assert!(a.frame_next.is_some(), "{}", a.status);
    (0..4).for_each(|_| turn(&mut a));
    a.run(&ctx, "start"); // while it goes round
    assert_eq!(a.laser.job_state(), Job::Running, "{}", a.status);
    a.laser.set_job(Job::Done); // a short job, over before the lap's time is up
    a.pending_cmd = None;
    for _ in 0..2000 {
        turn(&mut a);
        assert!(a.pending_cmd.is_none(), "{:?} by itself, after the job, the beam at 5 %", a.pending_cmd);
    }
}

#[test]
fn another_program_may_raise_the_power_of_a_running_job_without_permission() {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    let ctx = egui::Context::default();
    a.device = "Simulated laser".into();
    a.connect();
    a.prefs.automation_start = false;
    a.laser.set_job(Job::Running);
    assert_eq!(a.automation_reply(&ctx, "CMD", "power+"), "!", "Settings › Automation › “…and may start a job” is off");
}

#[test]
fn a_files_laser_switched_on_after_another_m_word_is_left_on_at_the_end() {
    gcarve_ui::store::freeze();
    let mut a = App::headless();
    a.load_run_file("x.nc", b"G21\nM8 M3 S500\nG1 X9 F600\n");
    assert_eq!(a.run_file.unwrap().1.last().map(String::as_str), Some("M5"));
}

// ---- K40 ----------------------------------------------------------------------------------------------------------

/// a board that can refuse a packet (bad CRC: it says so in its status) or lose a USB write, and knows if it is paused
#[derive(Default)]
struct Board {
    took: Vec<String>,
    refuse: bool,
    break_write: bool,
    bad: bool,
    paused: bool,
}
struct Usb(Rc<RefCell<Board>>);
unsafe impl Send for Usb {} // the test never lends it to another thread
impl k40_link::Ch341 for Usb {
    fn write(&mut self, b: &[u8]) -> Result<(), String> {
        let mut s = self.0.borrow_mut();
        if std::mem::take(&mut s.break_write) {
            return Err("USB write: timed out".into());
        }
        s.bad = std::mem::take(&mut s.refuse);
        if !s.bad {
            let t = String::from_utf8_lossy(&b[2..32]).trim_end_matches('F').to_string();
            s.paused ^= t == "PN";
            s.took.push(t);
        }
        Ok(())
    }
    fn status(&mut self) -> Result<u8, String> {
        Ok(if self.0.borrow().bad { gburn_core::k40::STATUS_ERROR } else { gburn_core::k40::STATUS_OK })
    }
}
fn k40_job() -> (k40_link::K40, Rc<RefCell<Board>>) {
    let b = Rc::new(RefCell::new(Board::default()));
    let mut k = k40_link::K40::new(Box::new(Usb(b.clone())), [300.0, 200.0], 48);
    let mut d = Document::default();
    d.bed = [300.0, 200.0];
    (0..40).for_each(|i| _ = d.add(geom::make_rect(10.0 + i as f64, 20.0, 200.0, 190.0), 0));
    let p = plan(&d, gburn_core::plan::Machine::default());
    let (egv, end) = gburn_core::k40::job_egv(&d, &p, &gburn_core::k40::K40Options { bed: d.bed, home_after: true, ppi: false }, k.at);
    k.start(&egv, end, 1.0);
    k.tick(1.02);
    assert_eq!(k.phase, ruida_link::Phase::Sending);
    (k, b)
}

#[test]
fn a_stop_the_k40_refuses_is_neither_repeated_nor_told() {
    let (mut k, b) = k40_job();
    b.borrow_mut().refuse = true; // as any packet can be: the job's own are sent again up to 8 times
    k.stop();
    (0..100).for_each(|i| k.tick(1.1 + i as f64 * 0.02));
    let told = k.error == laser::STOP_UNSURE;
    assert!(told || b.borrow().took.iter().any(|p| p == "I"), "the I never arrived, the board cuts on; phase {:?}, error {:?}", k.phase, k.error);
}

#[test]
fn a_pause_the_k40_refuses_shows_paused_while_it_burns() {
    let (mut k, b) = k40_job();
    b.borrow_mut().refuse = true;
    k.pause();
    (0..100).for_each(|i| k.tick(1.1 + i as f64 * 0.02));
    assert_eq!(k.phase == ruida_link::Phase::Paused, b.borrow().paused, "GBurn: {:?}, error {:?}; the board runs", k.phase, k.error);
}

#[test]
fn a_lost_resume_turns_the_k40s_next_pause_into_a_resume() {
    let (mut k, b) = k40_job();
    k.pause();
    assert!(b.borrow().paused);
    b.borrow_mut().break_write = true; // one USB write lost
    k.resume();
    k.tick(1.1);
    k.pause();
    assert_eq!(k.phase, ruida_link::Phase::Paused);
    assert!(b.borrow().paused, "PN toggles: pressing Pause started the laser again");
}

// ---- Ruida --------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Wire {
    got: Vec<Vec<u8>>,
    back: VecDeque<Vec<u8>>,
    err: Option<String>,
    mute: bool,
}
struct Udp(Rc<RefCell<Wire>>);
unsafe impl Send for Udp {} // the test never lends it to another thread
impl ruida_link::Datagram for Udp {
    fn send(&mut self, b: &[u8]) {
        use gburn_core::ruida::{swizzle, unswizzle, ACK};
        let mut s = self.0.borrow_mut();
        if s.mute {
            return;
        }
        let u = unswizzle(&b[2..], 0x88);
        s.back.push_back(swizzle(&[ACK], 0x88));
        if u.starts_with(&[0xDA, 0x00]) {
            let run = (u[2] as u16) << 8 | u[3] as u16 == gburn_core::ruida::MEM_MACHINE_STATUS;
            s.back.push_back(swizzle(&[0xDA, 0x01, u[2], u[3], 0, 0, 0, 0, run as u8], 0x88)); // the job runs
        }
        s.got.push(u);
    }
    fn recv(&mut self) -> Option<Vec<u8>> {
        self.0.borrow_mut().back.pop_front()
    }
    fn passing(&self) -> bool {
        true // as the real one: one send_to that failed
    }
    fn error(&mut self) -> Option<String> {
        self.0.borrow_mut().err.take()
    }
}
fn ruida_job(packets: usize) -> (ruida_link::Ruida, Rc<RefCell<Wire>>, f64) {
    let w = Rc::new(RefCell::new(Wire::default()));
    let mut r = ruida_link::Ruida::with_link(Box::new(Udp(w.clone())), "test", Default::default()).unwrap();
    let mut t = 0.0;
    turn(&mut r, &mut t, 100);
    let one: Vec<u8> = [vec![0xA8], vec![1u8; 10]].concat();
    r.start(&one.repeat(91 * packets), t);
    (r, w, t)
}
fn turn(r: &mut ruida_link::Ruida, t: &mut f64, n: usize) {
    for _ in 0..n {
        *t += 0.05;
        r.tick(*t);
    }
}

#[test]
fn one_failed_send_ends_a_ruida_upload_and_no_stop_goes_out() {
    let (mut r, w, mut t) = ruida_job(40);
    turn(&mut r, &mut t, 6);
    w.borrow_mut().err = Some("Couldn't send to 10.0.0.5: No buffer space available".into()); // what Udp::error gives for one send_to
    turn(&mut r, &mut t, 200);
    let stop = w.borrow().got.iter().any(|p| *p == gburn_core::ruida::cmd_stop());
    assert!(r.phase == ruida_link::Phase::Running || stop, "{:?} at {} of {}: a lost packet is sent again 8 times, a failed send never, and the laser goes on with the part it has", r.phase, r.acked, r.total);
}

#[test]
fn a_failed_send_while_a_ruida_upload_is_paused_loses_the_rest_and_the_job_counts_as_sent() {
    let (mut r, w, mut t) = ruida_job(40);
    turn(&mut r, &mut t, 6);
    r.pause();
    turn(&mut r, &mut t, 2);
    w.borrow_mut().err = Some("Couldn't send to 10.0.0.5: No buffer space available".into());
    turn(&mut r, &mut t, 2);
    r.resume();
    turn(&mut r, &mut t, 2000);
    let arrived = w.borrow().got.iter().filter(|p| p[0] == 0xA8).count();
    assert!(arrived == r.total || r.phase == ruida_link::Phase::Failed, "{:?}, {} of {} packets counted as sent; {arrived} arrived (the status questions were counted as the job)", r.phase, r.acked, r.total);
}

#[test]
fn a_pause_that_never_reached_the_ruida_shows_paused() {
    let (mut r, w, mut t) = ruida_job(3);
    turn(&mut r, &mut t, 40);
    assert_eq!(r.phase, ruida_link::Phase::Running);
    w.borrow_mut().mute = true; // Wi-Fi gone for a few seconds
    r.pause();
    turn(&mut r, &mut t, 100);
    w.borrow_mut().mute = false;
    turn(&mut r, &mut t, 100);
    let there = w.borrow().got.iter().any(|p| *p == gburn_core::ruida::cmd_pause());
    assert_eq!(there, r.phase == ruida_link::Phase::Paused, "the Pause never arrived and is not tried again; the controller says {}, GBurn {:?} (error: {})", r.state_text(), r.phase, r.error);
}

// ---- galvo --------------------------------------------------------------------------------------------------------

/// (pin, source), writes fail?, answers fail?
type Pins = std::sync::Arc<std::sync::Mutex<([u16; 2], bool, bool)>>;
struct Lmc(Pins);
impl galvo_link::Usb for Lmc {
    fn write(&mut self, b: &[u8]) -> Result<(), String> {
        let mut s = self.0.lock().unwrap();
        if s.1 {
            return Err("USB write: timed out".into());
        }
        let (op, v) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
        match op {
            gburn_core::galvo::WRITE_PORT if b.len() == 12 => s.0[0] = v,
            gburn_core::galvo::FIBER_SET_MO if b.len() == 12 => s.0[1] = v,
            _ => {}
        }
        Ok(())
    }
    fn read8(&mut self) -> Result<[u8; 8], String> {
        if self.0.lock().unwrap().2 {
            return Err("USB read: timed out".into());
        }
        let mut r = [0u8; 8];
        r[6..8].copy_from_slice(&(gburn_core::galvo::STATUS_READY | gburn_core::galvo::STATUS_BUSY).to_le_bytes());
        Ok(r)
    }
}

#[test]
fn a_stop_after_a_galvo_failure_leaves_the_source_armed_when_one_answer_is_lost() {
    let mut d = gburn_core::sample();
    d.bed = [200.0, 200.0];
    let opts = gburn_core::galvo::GalvoOptions { field_mm: 200.0, ..Default::default() };
    let l = gburn_core::galvo::job_list(&d, &plan(&d, gburn_core::plan::Machine::default()), &opts, &|_| gburn_core::galvo::LayerGalvo { freq_khz: 30.0, pulse_width: 0 }).0;
    let pins = Pins::default();
    let mut g = galvo_link::Galvo::new(Box::new(Lmc(pins.clone())), opts, None);
    (0..20).for_each(|k| g.tick(k as f64 * 0.02));
    g.start(&l, 1.0);
    g.tick(1.1);
    pins.lock().unwrap().1 = true; // the USB hangs: nothing `fail` sends arrives
    (0..3).for_each(|k| g.tick(1.2 + k as f64));
    assert_eq!((g.phase, pins.lock().unwrap().0), (galvo_link::Phase::Failed, [1, 1]));
    (pins.lock().unwrap().1, pins.lock().unwrap().2) = (false, true); // it takes commands again, the answers are late
    g.stop();
    g.stop();
    assert_eq!(pins.lock().unwrap().0, [0, 0], "[beam pin, source] after two presses of Stop ({})", g.error);
}

/// Pause, then Stop. The tab stalls for a while right after it: the laser's answer lies
/// there, but the wait counted the stall and gave up before it was read. A board that starts anew takes two seconds.
#[test]
fn a_stop_after_a_pause_is_confirmed_through_a_stalled_frame_and_by_a_slow_board() {
    for (what, stall, quiet, sure) in [("a stalled tab", 4.0, 0.0, true), ("a slow board", 0.0, 2.0, true), ("a dead board", 0.0, 60.0, false)] {
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut l = Laser::default();
        l.connect_tcp(&lis.local_addr().unwrap().to_string()).unwrap();
        let mut c = lis.accept().unwrap().0;
        c.set_nonblocking(true).unwrap();
        let (mut t, alarm) = (0.0, std::cell::Cell::new(false));
        let mut turn = |l: &mut Laser, dt: f64| {
            t += dt;
            l.tick(t, dt);
            l.settle();
            alarm.set(alarm.get() || l.alert.as_deref() == Some(crate::laser::STOP_UNSURE)); // (also for a moment only)
        };
        let say = |l: &Laser, c: &mut std::net::TcpStream, s: &str| {
            let _ = l;
            c.write_all(s.as_bytes()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        turn(&mut l, 0.05);
        say(&l, &mut c, "Grbl 1.1h ['$' for help]\r\n<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n$30=1000\r\n$32=1\r\nok\r\n");
        (0..4).for_each(|_| turn(&mut l, 0.05));
        l.start(&(0..500).map(|i| format!("G1X{i}S500")).collect::<Vec<_>>(), 0.2);
        (0..4).for_each(|_| turn(&mut l, 0.05));
        l.pause();
        say(&l, &mut c, "<Hold:0|MPos:5.000,0.000,0.000|FS:0,0>\r\n");
        (0..10).for_each(|_| turn(&mut l, 0.05));
        assert_eq!((l.job_state(), l.status.state.as_str()), (Job::Paused, "Hold:0"), "{what}");
        let mut b = [0; 65536];
        while let Ok(1..) = c.read(&mut b) {}
        l.alert = None;
        l.stop_checked();
        turn(&mut l, 0.02);
        let n = c.read(&mut b).unwrap_or(0);
        assert!(b[..n].contains(&0x18), "{what}: the reset went out");
        for _ in 0..(quiet / 0.05) as usize {
            turn(&mut l, 0.05);
        }
        if quiet < 10.0 {
            say(&l, &mut c, "\r\nGrbl 1.1h ['$' for help]\r\n<Idle|MPos:5.000,0.000,0.000|FS:0,0>\r\n");
        }
        if stall > 0.0 {
            turn(&mut l, stall);
        }
        (0..6).for_each(|_| turn(&mut l, 0.05));
        assert_eq!(alarm.get(), !sure, "{what}: {:?}", l.alert);
    }
}
