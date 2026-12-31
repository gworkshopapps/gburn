//! Review of December 30, 2026: the faults that could leave the beam on or burn too strong (fixed in 0.4.58).

use super::*;
use crate::{k40_link, ruida_link};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::rc::Rc;

/// a controller worked by hand: the test reads what came and says what it answers
pub(super) struct Hand {
    c: std::net::TcpStream,
    /// every byte received
    pub raw: Vec<u8>,
    held: Vec<u8>,
    pub lines: Vec<String>,
    t: f64,
    /// lines answered
    done: usize,
}
impl Hand {
    pub fn on(l: &mut Laser) -> Hand {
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
    pub fn turn(&mut self, l: &mut Laser, n: usize) {
        for _ in 0..n {
            self.t += 0.02;
            l.tick(self.t, 0.02);
            l.settle();
            self.hear();
        }
    }
    pub fn say(&mut self, l: &mut Laser, s: &str) {
        self.c.write_all(s.as_bytes()).unwrap();
        l.settle();
        self.turn(l, 2);
    }
    /// answer the next line that waits ("ok")
    fn ok(&mut self, l: &mut Laser) {
        self.done += 1;
        self.say(l, "ok\r\n");
    }
    /// GRBL's hello, idle at 0,0, with this $30
    pub fn grbl(&mut self, l: &mut Laser, s: u32) {
        self.say(l, &format!("Grbl 1.1h ['$' for help]\r\n<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n$30={s}\r\n$32=1\r\nok\r\n"));
        self.turn(l, 3);
        self.say(l, &format!("$30={s}\r\n$32=1\r\nok\r\n"));
        (self.lines, self.raw, self.done) = (vec![], vec![], 0);
    }
}
fn ring(n: usize) -> Vec<Pt> {
    (0..n).map(|i| pt(150.0 + 50.0 * (i as f64 * 0.3).cos(), 150.0 + 50.0 * (i as f64 * 0.3).sin())).collect()
}

#[test]
fn a_new_power_scale_counts_before_anything_fires() {
    gcarve_ui::store::freeze();
    for (typed, answer, now) in [("$30=255", "ok\r\n", 255.0), ("$30=1000", "error:8\r\n", 255.0), ("$RST=$", "ok\r\n", 1000.0)] {
        for by_box in [false, true] {
            if by_box && !typed.starts_with("$30") {
                continue;
            }
            let mut a = App::headless();
            let ctx = egui::Context::default();
            a.machine.s_max = 0.0;
            let was = if typed == "$30=255" { 1000 } else { 255 };
            let mut h = Hand::on(&mut a.laser);
            h.grbl(&mut a.laser, was);
            assert_eq!(a.s_max(), was as f64);
            if by_box {
                assert!(a.laser.write_setting(30, typed[4..].parse().unwrap())); // GRBL Settings
            } else {
                a.laser.typed_line(typed); // the console, a macro
            }
            h.say(&mut a.laser, answer);
            a.doc.layers.iter_mut().for_each(|l| l.power = 25.0);
            a.changed();
            for cmd in ["start", "frame", "fire"] {
                a.run(&ctx, cmd);
                assert!(a.laser.job_state() == Job::None && a.status.contains("$30"), "{typed} {cmd}: {}", a.status);
            }
            h.lines.clear();
            h.turn(&mut a.laser, 10);
            assert!(!h.lines.iter().any(|l| l == "$$"), "too early: GRBL is still writing its memory");
            h.turn(&mut a.laser, 40);
            assert_eq!(h.lines.iter().filter(|l| *l == "$$").count(), 1, "{:?}", h.lines);
            h.say(&mut a.laser, &format!("$30={now}\r\n$32=1\r\nok\r\n"));
            assert_eq!(a.s_max(), now, "{typed}");
            a.run(&ctx, "start");
            assert_eq!(a.laser.job_state(), Job::Running, "{}", a.status);
            let s = a.plan.as_ref().unwrap().2.iter().filter_map(|l| l.split('S').nth(1)?.trim().parse::<f64>().ok()).fold(0.0, f64::max);
            assert!((s - now * 0.25).abs() < 1.5, "a 25 % layer burns at S{s} of {now}");
        }
    }
}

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

/// a line GRBL refuses for another reason, when the frame's last lines are all with the link already
#[test]
fn a_refused_line_near_the_end_of_a_powered_frame_stops_it() {
    let mut l = Laser::default();
    let mut h = Hand::on(&mut l);
    h.grbl(&mut l, 1000);
    let pts = ring(20);
    let all = 3 + pts.len() + 2;
    l.frame_path(&pts, 6000.0, 20.0, None);
    h.turn(&mut l, 2);
    while h.lines.len() < all {
        h.ok(&mut l);
    }
    h.say(&mut l, "error:2\r\n");
    h.turn(&mut l, 5);
    assert!(h.raw.contains(&0x18), "refused, and the beam-off line may never come: {:?}", l.alert);
}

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
    (0..40).for_each(|i| {
        d.add(geom::make_rect(10.0 + i as f64, 20.0, 200.0, 190.0), 0);
    });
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
