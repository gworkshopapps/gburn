// "so is a faithful messenger to them that send him: for he refresheth the soul of his masters." Proverbs 25:13 (KJV)
//! The machine side: a link (serial port, or the built-in simulated GRBL controller) and the GRBL conversation over
//! it: status polling, jogging, homing, framing, streaming a job with buffer accounting. The app calls `tick` every
//! frame and the link hands over whatever bytes arrived; on the desktop a USB / network GRBL link (`Paced`) keeps the
//! controller's buffer full from its own thread between frames, in the browser a USB one from a worker. Safety: nothing here fires the laser except a
//! job started with `start`; `frame` moves with the beam off.

#[cfg(not(target_arch = "wasm32"))]
use crate::galvo_link::{Galvo, Phase as GPhase};
#[cfg(not(target_arch = "wasm32"))]
use crate::k40_link::K40;
use crate::ruida_link::{Phase, Ruida};
use gburn_core::MM_PER_IN;
use gcarve_core::grbl::{self, GrblSim, GrblStreamer, MachineStatus, SimConfig};
use std::collections::VecDeque;

/// What a link must be to be lent to `Keeper`: Send on the desktop (it has a thread), anything in the browser.
#[cfg(not(target_arch = "wasm32"))]
pub trait Threads: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send> Threads for T {}
#[cfg(target_arch = "wasm32")]
pub trait Threads {}
#[cfg(target_arch = "wasm32")]
impl<T> Threads for T {}

/// A line of G-code without its comments and spaces, in capitals; "" for a line that is none ("$SD/Run=/bracket_M3.nc")
fn bare(l: &str) -> String {
    let (mut out, mut note) = (String::new(), false);
    for c in l.chars().take_while(|c| *c != ';') {
        match c {
            '(' => note = true,
            ')' => note = false,
            c if !note && !c.is_whitespace() => out.push(c.to_ascii_uppercase()),
            _ => {}
        }
    }
    if out.starts_with(['$', '[']) { String::new() } else { out }
}
/// The M commands in a line: "N10 (x) G1 X5 m 03 S9" → 3
fn m_words(l: &str) -> Vec<u32> {
    let l = bare(l);
    l.match_indices('M').filter_map(|(i, _)| l[i + 1..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).collect()
}
/// Lines typed in the Console, macros and Fire: what they may have left on. Safe side: a switch-on counts wherever it
/// stands, only a line that is nothing but the switch-off counts as one, and one question of the browser too many is fine.
#[derive(Clone, Copy, Default)]
struct HandBeam {
    /// M3 / M4, M106 (a laser on the fan pin): in force until a line that is only the switch-off, a Stop or a job that ends
    /// dark, whatever the board reports (S 0 over a standing head comes back with the next move)
    on: bool,
    fan: bool,
    /// something was typed since the last Stop or job: what a GRBL laser runs then may be that (it says Idle while it waits
    /// out a G4 in the middle of a macro)
    typed: bool,
    /// GRBL has said three times since the last line or job that it stands still with the beam off
    settled: bool,
    calm: u8,
}
impl HandBeam {
    fn line(&mut self, l: &str) {
        let b = bare(l);
        if !b.contains(|c: char| c.is_ascii_alphanumeric()) {
            return; // (nothing, or a realtime ? ! ~, which gets no ok)
        }
        (self.typed, self.settled, self.calm) = (true, false, 0);
        match b.as_str() {
            "M5" | "M05" | "M5S0" | "M05S0" => self.on = false,
            "M107" | "M106S0" => self.fan = false,
            _ => {
                let m = m_words(l);
                self.on |= m.iter().any(|m| matches!(m, 3 | 4));
                self.fan |= m.contains(&106);
            }
        }
    }
    /// a GRBL status report
    fn report(&mut self, dark: bool) {
        self.calm = if dark { self.calm.saturating_add(1) } else { 0 };
        self.settled |= self.calm >= 3;
    }
    /// a job starts: its last switch leaves the beam off
    fn job(&mut self, lines: &[String]) {
        (self.settled, self.calm) = (false, 0);
        match lines.iter().rev().find(|l| l.contains(['M', 'm']) && m_words(l).iter().any(|m| matches!(m, 3..=5 | 106 | 107))).map(|l| bare(l)).as_deref() {
            Some("M5" | "M05" | "M5S0" | "M05S0") => (self.on, self.typed) = (false, false),
            Some("M107" | "M106S0") => (self.fan, self.typed) = (false, false),
            Some(l) if m_words(l).contains(&5) && !m_words(l).iter().any(|m| matches!(m, 3 | 4 | 106)) => (self.on, self.typed) = (false, false),
            Some(on) => self.line(on), // it ends with the beam on, or in a way that isn't plain
            None => {}
        }
    }
}

/// Feeds a job between the app's frames when its link doesn't pace itself (`Paced`, a USB GRBL in the browser): GRBL
/// through GBurn Link and Marlin in the browser, xTool everywhere. A frame comes every 17 – 50 ms, and those got one
/// buffer full (the xTool S1: one line) a frame. Between frames the laser sits here and a thread (the browser: a page
/// timer) calls the same `tick`, so every rule stays in one place; a frame takes it back while it draws (GCarve's Keeper).
/// ponytail: in the browser a very long frame still delays the timer; a worker, as for USB GRBL, if that shows
pub struct Keeper(std::sync::Arc<std::sync::Mutex<Lent>>);

#[derive(Default)]
struct Lent {
    /// the laser, while no frame draws
    laser: Option<Laser>,
    /// the app's clock minus `clock()`
    ahead: f64,
}

impl Keeper {
    #[cfg_attr(target_arch = "wasm32", allow(clippy::arc_with_non_send_sync))] // one struct for both; the browser has one thread
    pub fn new() -> Keeper {
        let slot = std::sync::Arc::new(std::sync::Mutex::new(Lent::default()));
        let weak = std::sync::Arc::downgrade(&slot);
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(2));
            let Some(slot) = weak.upgrade() else { return };
            let mut g = slot.lock().unwrap_or_else(|e| e.into_inner());
            let now = clock() + g.ahead;
            if let Some(l) = &mut g.laser {
                l.between(now);
            }
        });
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::{closure::Closure, JsCast};
            let step = Closure::<dyn FnMut()>::new(move || {
                let Some(slot) = weak.upgrade() else { return };
                let Ok(mut g) = slot.try_lock() else { return };
                let now = clock() + g.ahead;
                let hidden = web_sys::window().and_then(|w| w.document()).is_none_or(|d| d.hidden());
                match &mut g.laser {
                    Some(l) if hidden => l.page_hidden(now),
                    Some(l) => l.between(now),
                    None => {}
                }
            });
            if let Some(w) = web_sys::window() {
                let f = step.as_ref().unchecked_ref();
                let _ = w.set_interval_with_callback_and_timeout_and_arguments_0(f, 5);
                // the moment an answer arrives (Marlin and the xTool S1 wait for one after every line)
                let _ = w.add_event_listener_with_callback("gc-link-data", f);
                // at once when the tab is hidden: its timers only run once a second
                let _ = w.document().map(|d| d.add_event_listener_with_callback("visibilitychange", f));
            }
            step.forget(); // lives as long as the page
            // index.html calls these: `gburnLeaving` before the page closes or reloads (true = ask first), `gburnGone` as it goes
            let hook = |name: &str, f: fn(&mut Laser, f64) -> bool| {
                let weak = std::sync::Arc::downgrade(&slot);
                let c = Closure::<dyn FnMut() -> bool>::new(move || {
                    let Some(slot) = weak.upgrade() else { return false };
                    let Ok(mut g) = slot.try_lock() else { return false };
                    let now = clock() + g.ahead;
                    g.laser.as_mut().is_some_and(|l| f(l, now))
                });
                if let Some(w) = web_sys::window() {
                    let _ = js_sys::Reflect::set(&w, &name.into(), c.as_ref());
                }
                c.forget();
            };
            hook("gburnLeaving", Laser::page_leaving);
            hook("gburnGone", |l, now| {
                l.page_gone(now);
                true
            });
        }
        Keeper(slot)
    }
    /// start of a frame
    pub fn take(&self, laser: &mut Laser) {
        if let Some(l) = self.0.lock().unwrap_or_else(|e| e.into_inner()).laser.take() {
            *laser = l;
        }
        #[cfg(target_arch = "wasm32")]
        CRASH_STOP.set(laser.crash_stop());
    }
    /// end of a frame; `now` = the app's clock
    pub fn give(&self, laser: &mut Laser, now: f64) {
        #[cfg(target_arch = "wasm32")]
        CRASH_STOP.set(laser.crash_stop());
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Lent { laser: Some(std::mem::take(laser)), ahead: now - clock() };
    }
}

/// seconds, for `Keeper`: the frame's time was read at its start, so `give` is a few ms behind; `between` never goes back
pub fn clock() -> f64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
    }
    #[cfg(target_arch = "wasm32")]
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now() / 1000.0)
}

pub trait Link: Threads {
    fn send(&mut self, bytes: &[u8]);
    fn recv(&mut self) -> Vec<u8>;
    /// the link broke (network GRBL: the controller or GBurn Link went away)
    fn error(&mut self) -> Option<String> {
        None
    }
    /// simulated time moves with the app's clock
    fn tick(&mut self, _dt: f64) {}
    fn name(&self) -> String;
    /// The link itself waits for the controller's answers (`Paced`): at most `bytes` unanswered (1 = a line at a time,
    /// 0 = off, lines pass straight on)
    fn pace(&mut self, _bytes: usize) {}
    /// forget the lines still waiting there; `answers` = the controller's outstanding answers too (after a quick stop)
    fn drop_queued(&mut self, _answers: bool) {}
    fn paced(&self) -> bool {
        false
    }
    /// true: the job's lines wait, only what comes from now on goes out, ahead of them (the pause after a sleep; a board
    /// that stands idle may ignore the hold, and Marlin has none). false: Resume
    fn hold(&mut self, _on: bool) {}
    /// throw away what the port hasn't sent yet: a reset must not wait behind it
    #[cfg(not(target_arch = "wasm32"))]
    fn clear(&mut self) {}
    /// something written isn't out yet
    #[cfg(not(target_arch = "wasm32"))]
    fn unsent(&mut self) -> bool {
        false
    }
    /// tests: come back once everything written has gone out and everything that came is in
    #[cfg(test)]
    fn settle(&mut self) {}
    /// see `asleep` (the tests put the computer to sleep here)
    #[cfg(not(target_arch = "wasm32"))]
    fn asleep(&mut self) -> f64 {
        asleep()
    }
}

/// Seconds this computer has slept since it started (a clock that counts sleep less one that doesn't): no slow frame, busy
/// computer or corrected wall clock looks like a sleep.
#[cfg(not(target_arch = "wasm32"))]
pub fn asleep() -> f64 {
    #[cfg(unix)]
    {
        let read = |id| {
            let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
            unsafe { libc::clock_gettime(id, &mut t) };
            t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
        };
        #[cfg(target_os = "macos")]
        let (all, awake) = (libc::CLOCK_MONOTONIC_RAW, libc::CLOCK_UPTIME_RAW);
        #[cfg(not(target_os = "macos"))]
        let (all, awake) = (libc::CLOCK_BOOTTIME, libc::CLOCK_MONOTONIC);
        read(all) - read(awake)
    }
    #[cfg(windows)]
    {
        let mut t = 0u64;
        unsafe {
            QueryUnbiasedInterruptTime(&mut t);
            GetTickCount64() as f64 / 1000.0 - t as f64 / 1e7
        }
    }
}
/// The computer slept since the last look
#[cfg(not(target_arch = "wasm32"))]
fn slept(last: &mut Option<f64>, now: f64) -> bool {
    last.replace(now).is_some_and(|l| now - l > 2.0)
}

/// "ok", also Marlin's with its buffer state behind it (ADVANCED_OK: "ok P15 B3")
fn is_ok(line: &str) -> bool {
    line == "ok" || line.starts_with("ok ")
}

/// A desktop link run on its own thread that keeps GRBL's 128-byte buffer full by itself, answer by answer. The app
/// only looks every frame (50 ms, slower when the window is hidden), and a picture's short lines run faster than that:
/// a job fed from the frame loop crawled where LaserGRBL ran at full speed (ticket #294, 2026-12-09). Realtime bytes
/// (? ! ~ reset, overrides) go out at once; a reset forgets everything queued. Marlin and the synchronous transfer: one line
/// at a time, the next as soon as its ok is in. Off (xTool) = bytes pass straight on.
#[cfg(not(target_arch = "wasm32"))]
pub struct Paced {
    tx: Option<std::sync::mpsc::Sender<PaceMsg>>,
    thread: Option<std::thread::JoinHandle<()>>,
    rx: std::sync::mpsc::Receiver<Result<Vec<u8>, String>>,
    name: String,
    cap: usize,
    err: Option<String>,
}

#[cfg(not(target_arch = "wasm32"))]
enum PaceMsg {
    Bytes(Vec<u8>),
    Pace(usize),
    Drop(bool),
    Hold(bool),
    #[cfg(test)]
    Settle(std::sync::mpsc::Sender<()>),
}

#[cfg(not(target_arch = "wasm32"))]
impl Paced {
    pub fn new(mut link: Box<dyn Link + Send>) -> Paced {
        use std::sync::mpsc::{channel, TryRecvError};
        let name = link.name();
        let (tx, wrx) = channel::<PaceMsg>();
        let (wtx, rx) = channel();
        let thread = std::thread::spawn(move || {
            let (mut q, mut fly) = (VecDeque::<Vec<u8>>::new(), VecDeque::<usize>::new());
            let (mut used, mut cap, mut pend, mut part) = (0usize, 0usize, Vec::new(), Vec::new());
            // a refused line: nothing more goes out until the app has seen it (`Drop` / `Pace`), however slow its frames
            let mut halt = false;
            // the computer slept: no line goes out until the app has paused the job (it sees the same clock)
            // (`told`: it has; its lines now go ahead of the job's, `pri`)
            let (mut nap, mut held, mut told, mut pri) = (None, false, false, VecDeque::<Vec<u8>>::new());
            #[cfg(test)]
            let mut ask: Option<(std::sync::mpsc::Sender<()>, u8)> = None;
            let realtime = |c: u8| matches!(c, b'?' | b'!' | b'~' | 0x18) || c >= 0x80;
            loop {
                held |= slept(&mut nap, link.asleep()) && cap > 0;
                let mut busy = false;
                loop {
                    match wrx.try_recv() {
                        Ok(PaceMsg::Pace(p)) => {
                            // (another cap: what the controller hasn't answered yet still sits in its buffer)
                            if p == 0 || cap == 0 {
                                used = 0;
                                fly.clear();
                            }
                            (cap, halt, held, told) = (p, false, false, false);
                        }
                        Ok(PaceMsg::Drop(answers)) => {
                            q.clear();
                            pri.clear();
                            (halt, held, told) = (false, false, false);
                            if answers {
                                used = 0;
                                fly.clear();
                            }
                        }
                        #[cfg(test)]
                        Ok(PaceMsg::Settle(s)) => ask = Some((s, 3)),
                        Ok(PaceMsg::Hold(on)) => {
                            (held, told) = (on, on);
                            if !on {
                                pri.drain(..).rev().for_each(|l| q.push_front(l));
                            }
                        }
                        Ok(PaceMsg::Bytes(b)) if cap == 0 => {
                            q.drain(..).for_each(|l| link.send(&l));
                            link.send(&b);
                        }
                        Ok(PaceMsg::Bytes(b)) => {
                            for c in b {
                                if pend.is_empty() && realtime(c) {
                                    if c == 0x18 {
                                        link.clear();
                                    }
                                    link.send(&[c]);
                                    if c == b'~' || c == 0x18 {
                                        (held, told) = (false, false);
                                    }
                                    if c == 0x18 {
                                        pri.clear();
                                        used = 0;
                                        q.clear();
                                        fly.clear();
                                    }
                                } else {
                                    pend.push(c);
                                    if c == b'\n' {
                                        let l = std::mem::take(&mut pend);
                                        if !halt {
                                            if told { &mut pri } else { &mut q }.push_back(l);
                                        }
                                    }
                                }
                            }
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Disconnected) => {
                            // Disconnect, quit: the reset or beam-off written just before still goes out (half a second at
                            // most), then the port closes without waiting for the rest
                            let t0 = std::time::Instant::now();
                            while t0.elapsed().as_millis() < 500 {
                                if !link.unsent() || link.error().is_some() {
                                    return;
                                }
                                std::thread::sleep(std::time::Duration::from_millis(5));
                                link.recv(); // writes on
                            }
                            return link.clear();
                        }
                    }
                    busy = true;
                }
                // as many whole lines as the controller holds (GRBL: 127 bytes; a longer line goes alone)
                loop {
                    let from = if pri.is_empty() && !held { &mut q } else { &mut pri };
                    let Some(l) = from.front() else { break };
                    if !fly.is_empty() && used + l.len() > cap {
                        break;
                    }
                    link.send(l);
                    (used, busy) = (used + l.len(), true);
                    fly.push_back(l.len());
                    from.pop_front();
                }
                let got = link.recv();
                for &c in &got {
                    if c != b'\n' {
                        if c != b'\r' {
                            part.push(c);
                        }
                        continue;
                    }
                    let line = String::from_utf8_lossy(&part);
                    let line = line.trim();
                    if is_ok(line) || line.starts_with("error") {
                        used -= fly.pop_front().unwrap_or(0).min(used);
                        if cap > 0 && !is_ok(line) {
                            halt = true;
                            q.clear();
                        }
                    } else if cap > 0 && line.starts_with("Grbl") {
                        // a restart answers nothing that was waiting, and the rest of a job must not follow: after an
                        // E-stop or a dip in the supply the head would start moving again from wherever it stood
                        (used, halt) = (0, true);
                        fly.clear();
                        q.clear();
                    } else if cap > 0 && line.starts_with("ALARM") {
                        halt = true;
                        q.clear();
                    }
                    part.clear();
                }
                if !got.is_empty() {
                    busy = true;
                    if wtx.send(Ok(got)).is_err() {
                        return;
                    }
                }
                if let Some(e) = link.error() {
                    let _ = wtx.send(Err(e));
                    return;
                }
                if !busy {
                    // (three rounds with nothing to do: the network hands bytes over a moment later)
                    #[cfg(test)]
                    if let Some((s, n)) = ask.take() {
                        if n == 0 {
                            let _ = s.send(());
                        } else {
                            ask = Some((s, n - 1));
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        });
        Paced { tx: Some(tx), thread: Some(thread), rx, name, cap: 0, err: None }
    }
    fn tell(&self, m: PaceMsg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(m);
        }
    }
}

/// A link that is closing gets this long to send its last bytes and close. A full port on a Mac holds `close` for 15 s:
/// its thread sits that out, not the window.
#[cfg(not(target_arch = "wasm32"))]
fn wait_a_little(t: std::thread::JoinHandle<()>) {
    let t0 = std::time::Instant::now();
    while !t.is_finished() && t0.elapsed().as_millis() < 700 {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// waits for the thread, or a quit would end it with the reset still unsent
#[cfg(not(target_arch = "wasm32"))]
impl Drop for Paced {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            wait_a_little(t);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Link for Paced {
    fn send(&mut self, bytes: &[u8]) {
        self.tell(PaceMsg::Bytes(bytes.to_vec()));
    }
    fn recv(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Ok(b) => out.extend(b),
                Err(e) => {
                    self.err.get_or_insert(e);
                }
            }
        }
        out
    }
    fn error(&mut self) -> Option<String> {
        self.err.take()
    }
    fn name(&self) -> String {
        self.name.clone()
    }
    #[cfg(test)]
    fn settle(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tell(PaceMsg::Settle(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
    }
    fn pace(&mut self, bytes: usize) {
        if self.cap != bytes {
            self.cap = bytes;
            self.tell(PaceMsg::Pace(bytes));
        }
    }
    fn paced(&self) -> bool {
        self.cap > 0
    }
    fn drop_queued(&mut self, answers: bool) {
        self.tell(PaceMsg::Drop(answers));
    }
    fn hold(&mut self, on: bool) {
        self.tell(PaceMsg::Hold(on));
    }
}

/// gcarve-core's grblHAL-like controller, run in the app: test the whole flow without a laser.
pub struct Sim(pub GrblSim);

impl Link for Sim {
    fn send(&mut self, bytes: &[u8]) {
        self.0.receive(bytes);
    }
    fn recv(&mut self) -> Vec<u8> {
        self.0.take_output().into_bytes()
    }
    fn tick(&mut self, dt: f64) {
        self.0.tick(dt);
    }
    fn name(&self) -> String {
        "Simulated laser".into()
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Serial {
    port: Box<dyn serialport::SerialPort>,
    path: String,
    /// the first real I/O error (a pulled cable): `error()` hands it over once and the link is dropped
    err: Option<String>,
    /// bytes the port hasn't taken yet: written on, never dropped
    out: Vec<u8>,
}

/// a job lost part way: Preview's slider sits where the lines stopped, so Start here picks it up after a reconnect
const RESUME_HINT: &str = ". The job stopped part way: reconnect, then Preview › ··· › Start here (the slider is where the lines stopped: move it back a little, the controller had some queued)";

/// A link that is already open can't lose its rights: "Access denied" there (in the PC's own language, e.g. "Accesso
/// negato") is how Windows reports a USB port that went away, and it reads like a rights problem. Say what happened and
/// keep the system's words for the problem report.
#[cfg(not(target_arch = "wasm32"))]
fn dropped(e: impl std::fmt::Display) -> String {
    format!("the connection dropped (the system said \"{}\")", e.to_string().trim_end_matches('.'))
}

/// Write as much of `out` as `w` takes now and keep the rest. A port or socket that is only busy (a write timeout, would
/// block, 0 bytes taken: Windows' "failed to write whole buffer") is not lost; any other error is, once.
#[cfg(not(target_arch = "wasm32"))]
fn pump(w: &mut dyn std::io::Write, out: &mut Vec<u8>, err: &mut Option<String>) {
    use std::io::ErrorKind::{Interrupted, TimedOut, WouldBlock};
    while !out.is_empty() {
        match w.write(out) {
            Ok(0) => break,
            Ok(k) => drop(out.drain(..k)),
            Err(e) if matches!(e.kind(), TimedOut | WouldBlock | Interrupted) => break,
            Err(e) => {
                err.get_or_insert(if e.kind() == std::io::ErrorKind::PermissionDenied { dropped(e) } else { e.to_string() });
                out.clear();
                break;
            }
        }
    }
}

/// Mac and Linux: a write to a full port waits until every byte has found room, however long that takes, and a Stop
/// waits with it. From here on the port takes what fits and `pump` keeps the rest (Windows: the port's timeout does that).
#[cfg(not(target_arch = "wasm32"))]
#[cfg_attr(windows, allow(unused_variables))]
pub fn never_block<P: PortHandle>(port: &P) {
    #[cfg(unix)]
    unsafe {
        let fd = port.as_raw_fd();
        libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK);
    }
}
#[cfg(unix)]
use std::os::fd::AsRawFd as PortHandle;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle as PortHandle;

#[cfg(not(target_arch = "wasm32"))]
impl Serial {
    pub fn open(path: &str, baud: u32, dtr: bool) -> Result<Serial, String> {
        let port = serialport::new(path, baud).dtr_on_open(dtr).timeout(std::time::Duration::from_millis(5)).open_native().map_err(|e| access_hint(format!("{path}: {e}")))?;
        never_block(&port);
        Ok(Serial { port: Box::new(port), path: path.to_string(), err: None, out: Vec::new() })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Link for Serial {
    fn send(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        pump(&mut *self.port, &mut self.out, &mut self.err);
    }
    fn recv(&mut self) -> Vec<u8> {
        pump(&mut *self.port, &mut self.out, &mut self.err); // called every frame: what didn't fit before goes now
        let n = match self.port.bytes_to_read() {
            Ok(n) => n as usize,
            Err(e) => {
                // NoDevice = the port is gone (Windows: "Access denied" / "file not found" on an open port)
                self.err.get_or_insert(if e.kind() == serialport::ErrorKind::NoDevice { dropped(e) } else { e.to_string() });
                0
            }
        };
        if n == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u8; n];
        match self.port.read(&mut buf) {
            Ok(k) => {
                buf.truncate(k);
                buf
            }
            Err(_) => Vec::new(),
        }
    }
    fn error(&mut self) -> Option<String> {
        self.err.take()
    }
    fn name(&self) -> String {
        self.path.clone()
    }
    fn clear(&mut self) {
        self.out.clear();
        let _ = self.port.clear(serialport::ClearBuffer::Output);
    }
    fn unsent(&mut self) -> bool {
        !self.out.is_empty() || self.port.bytes_to_write().unwrap_or(0) > 0
    }
}

/// GRBL over the network (FluidNC / grblHAL Telnet, usually port 23), desktop: a plain TCP stream.
#[cfg(not(target_arch = "wasm32"))]
pub struct Tcp {
    sock: std::net::TcpStream,
    addr: String,
    err: Option<String>,
    out: Vec<u8>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Tcp {
    /// "host" or "host:port" (23 when left out)
    pub fn open(addr: &str) -> Result<Tcp, String> {
        use std::net::ToSocketAddrs;
        let full = if addr.contains(':') { addr.to_string() } else { format!("{addr}:23") };
        let sa = full.to_socket_addrs().map_err(|e| format!("{full}: {e}"))?.next().ok_or(format!("{full}: no address"))?;
        let sock = std::net::TcpStream::connect_timeout(&sa, std::time::Duration::from_secs(4)).map_err(|e| format!("{full}: {e}"))?;
        sock.set_nonblocking(true).map_err(|e| e.to_string())?;
        let _ = sock.set_nodelay(true);
        Ok(Tcp { sock, addr: full, err: None, out: Vec::new() })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Link for Tcp {
    fn send(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        pump(&mut self.sock, &mut self.out, &mut self.err);
    }
    fn recv(&mut self) -> Vec<u8> {
        use std::io::Read;
        pump(&mut self.sock, &mut self.out, &mut self.err);
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match self.sock.read(&mut buf) {
                Ok(0) => {
                    self.err = Some("the controller closed the connection".into());
                    break;
                }
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    self.err = Some(e.to_string());
                    break;
                }
            }
        }
        out
    }
    fn error(&mut self) -> Option<String> {
        self.err.take()
    }
    fn name(&self) -> String {
        format!("GRBL at {}", self.addr)
    }
    fn clear(&mut self) {
        self.out.clear();
    }
    fn unsent(&mut self) -> bool {
        !self.out.is_empty()
    }
}

/// GRBL over the network from the browser: GBurn Link relays a WebSocket to the controller's TCP port.
#[cfg(target_arch = "wasm32")]
pub struct WsTcp {
    ws: crate::ruida_link::Ws,
    addr: String,
    /// sent while the socket was still opening: the reset and `$$` of a new connection, which got lost, so $30 (the power
    /// scale) and $32 were never known (found 2026-12-23)
    early: Vec<u8>,
}

#[cfg(target_arch = "wasm32")]
impl WsTcp {
    fn flush(&mut self) {
        use crate::ruida_link::Datagram;
        if !self.early.is_empty() && self.ws.is_open() {
            self.ws.send(&std::mem::take(&mut self.early));
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl Link for WsTcp {
    fn send(&mut self, bytes: &[u8]) {
        self.early.extend_from_slice(bytes);
        self.flush();
    }
    fn recv(&mut self) -> Vec<u8> {
        use crate::ruida_link::Datagram;
        self.flush();
        let mut out = Vec::new();
        while let Some(b) = self.ws.recv() {
            out.extend_from_slice(&b);
        }
        out
    }
    fn error(&mut self) -> Option<String> {
        use crate::ruida_link::Datagram;
        self.ws.error()
    }
    fn name(&self) -> String {
        format!("GRBL at {} (through GBurn Link)", self.addr)
    }
}

/// The browser's USB serial (Web Serial through gcarve-ui): the chooser opens on connect, bytes arrive in an inbox.
#[cfg(target_arch = "wasm32")]
pub struct WebSerial {
    pub desc: String,
    /// see `Paced`: the browser's own version of it, in a worker (gcarve-ui webserial)
    cap: usize,
}

#[cfg(target_arch = "wasm32")]
impl Link for WebSerial {
    fn send(&mut self, bytes: &[u8]) {
        let _ = gcarve_ui::webserial::write(bytes);
    }
    fn recv(&mut self) -> Vec<u8> {
        gcarve_ui::webserial::take()
    }
    fn pace(&mut self, bytes: usize) {
        if self.cap != bytes {
            self.cap = bytes;
            gcarve_ui::webserial::pace(bytes);
        }
    }
    fn paced(&self) -> bool {
        self.cap > 0
    }
    fn drop_queued(&mut self, answers: bool) {
        gcarve_ui::webserial::drop_queued(answers);
    }
    fn hold(&mut self, on: bool) {
        if !on {
            gcarve_ui::webserial::go_on(); // (it holds by itself)
        }
    }
    fn name(&self) -> String {
        if self.desc.is_empty() {
            "USB serial (Web Serial)".into()
        } else {
            self.desc.clone()
        }
    }
}

/// Linux and a USB serial laser that won't show or open: no access to the port, or brltty (a braille display
/// service Debian / Ubuntu install) taking CH340 boards (Creality Falcon, many diode lasers) so the port vanishes.
/// The browser's port list was closed with nothing picked (often because the laser isn't in it).
#[cfg(target_arch = "wasm32")]
pub const PORT_LIST_HINT: &str = "If your laser isn't in the browser's list: use a USB data cable (not charge-only), switch the laser on, install its USB driver (CH340 or CP210x on Windows), then Connect again; the GBurn desktop app also works";
/// Chrome's "Failed to open serial port" on Windows / Mac.
#[cfg(target_arch = "wasm32")]
pub const OPEN_FAILED_HINT: &str = "Another tab or program (GBurn, LightBurn, LaserGRBL) may have it: close them, unplug the laser's USB and plug it in again, then try again; if it keeps failing, reinstall the laser's USB driver (CH340 or CP210x) or try the GBurn desktop app";
pub const LINUX_SERIAL_HINT: &str = "Linux: another program may hold the port, you may need the dialout group (sudo usermod -aG dialout $USER, then log out and in), or brltty may be taking the laser's USB chip (sudo apt remove brltty, then plug the laser in again)";

/// Serial ports on this computer (empty on the web).
/// LightBurn's Find My Laser: each serial port opened at `baud` and listened to (most GRBL boards print their banner
/// when the port opens), then asked `$I` (build info); the ports that answer like GRBL, with the answer. No reset
/// is sent (another device on a port, say a printer mid-print, is left alone). Blocking: run it on a thread.
#[cfg(not(target_arch = "wasm32"))]
pub fn find_grbl(baud: u32) -> Vec<(String, String)> {
    use std::io::{Read, Write};
    let mut found = Vec::new();
    for name in ports() {
        let Ok(mut p) = serialport::new(&name, baud).timeout(std::time::Duration::from_millis(100)).open() else { continue };
        let mut got = String::new();
        let mut buf = [0u8; 256];
        for k in 0..30 {
            if k == 15 {
                let _ = p.write_all(b"$I\r\n");
            }
            if let Ok(n) = p.read(&mut buf) {
                got.push_str(&String::from_utf8_lossy(&buf[..n]));
            }
            if let Some(line) = got.lines().find(|l| l.contains("Grbl") || l.contains("grblHAL") || l.starts_with("[VER:")) {
                found.push((name.clone(), line.trim().to_string()));
                break;
            }
        }
    }
    found
}

pub fn ports() -> Vec<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let mut v: Vec<String> =
            serialport::available_ports().map(|ps| ps.into_iter().map(|p| p.port_name).filter(|n| !n.contains("Bluetooth") && !n.contains("debug-console")).collect()).unwrap_or_default();
        v.sort();
        v.dedup();
        return v;
    }
    #[allow(unreachable_code)]
    Vec::new()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    None,
    Running,
    Paused,
    Done,
    Failed,
}

pub struct Laser {
    link: Option<Box<dyn Link>>,
    /// the browser's port chooser is open (Web Serial)
    #[cfg(target_arch = "wasm32")]
    pub web_opening: bool,
    /// seconds since the Web Serial port opened, and whether it was already opened again once (a board that restarts
    /// when its port opens is "lost" in its first seconds: the browser reopens it without the chooser, like the desktop)
    #[cfg(target_arch = "wasm32")]
    web_age: f64,
    #[cfg(target_arch = "wasm32")]
    web_retried: bool,
    /// the port being opened is for a Ruida (Web Serial, its options), not GRBL
    #[cfg(target_arch = "wasm32")]
    web_ruida: Option<gburn_core::ruida::RdOptions>,
    /// a Ruida controller over the network instead of a GRBL link (the browser goes through GBurn Link)
    pub ruida: Option<Ruida>,
    /// the serial port in use (path, baud), seconds since it opened, and a reopen waiting (seconds left): a board that
    /// restarts when its port opens (native-USB ESP32 / STM32) comes back as a new device and the old handle dies
    /// ("Access denied" on Windows), so a link lost in its first seconds, before the board said anything, opens again once
    #[cfg(not(target_arch = "wasm32"))]
    serial: Option<(String, u32)>,
    #[cfg(not(target_arch = "wasm32"))]
    link_age: f64,
    #[cfg(not(target_arch = "wasm32"))]
    reopen_in: Option<f64>,
    /// an EZCAD2 galvo board over USB (desktop)
    #[cfg(not(target_arch = "wasm32"))]
    pub galvo: Option<Galvo>,
    /// a K40 (Lihuiyu M2 Nano) board over USB (desktop)
    #[cfg(not(target_arch = "wasm32"))]
    pub k40: Option<K40>,
    /// an xTool M1 on old firmware over HTTP (desktop): the job goes up, its button starts it
    #[cfg(not(target_arch = "wasm32"))]
    pub m1: Option<crate::m1_link::M1>,
    /// the bed the galvo maps the field onto (design mm)
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))] // the galvo's field (desktop only)
    pub bed: [f64; 2],
    /// the link is the simulator: its reports are inches (gcarve-core's CNC sim), a real GRBL reports mm
    pub sim: bool,
    pub status: MachineStatus,
    rx: String,
    pub log: VecDeque<String>,
    /// a note the app should show in its status bar (a port that wouldn't open, a lost link); taken each frame
    pub alert: Option<String>,
    /// the computer slept or the browser tab was hidden: nothing that repeats by itself goes on (the app takes it)
    pub interrupted: bool,
    /// the link is a USB port of the browser (its port's state says nothing about any other link)
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    web_usb: bool,
    told_silent: bool,
    /// how long the link is open (s); a Stop nothing confirmed, and how long ago that was
    open_for: f64,
    unsure: Option<f64>,
    streamer: GrblStreamer,
    pub job: Job,
    last_poll: f64,
    /// when the board last said anything (counts in a job only)
    heard: f64,
    /// $30 read from the controller (the S value for 100 %), 0 until known
    pub s_max: f64,
    /// $30 may have changed since it was read: when `$$` was last asked for (`rescaling`)
    rescale: Option<f64>,
    /// … and the board has listed settings since it was asked (one without a $30 line ends the wait with its ok)
    listed: bool,
    /// … `$$` went out since the change: an answer from before it is the old value
    asked: bool,
    now: f64,
    /// $$ requested: settings lines are read for $30
    settings: Vec<(i32, f64)>,
    /// seconds the job ran so far (its start time on the app clock)
    job_started: f64,
    pub job_seconds: f64,
    /// GRBL machine whose 0,0 is another corner: Some(bed width / height) mirrors X / Y (frames, jogs, the position)
    pub mirror: [Option<f64>; 2],
    /// GRBL machine wired with X and Y the other way round (Machine Settings › Swap X / Y)
    pub swap: bool,
    /// LightBurn's synchronous transfer: one line at a time, the next after its ok (controllers that drop characters)
    pub sync: bool,
    /// GRBL: Z when the running (or stopped) job began, and the way back the next one starts with (`z_left`)
    z_from: Option<f64>,
    z_back: f64,
    /// $32 = 0: this pause's beam-off byte is out (a second one would switch the beam on again)
    hold_off: bool,
    /// lines the streamer gave out that wait to be sent one by one (sync), and how many were sent this job
    held: VecDeque<String>,
    sent: usize,
    /// a frame's lines waiting for room in the controller's buffer, and the lengths of those not answered yet
    frame_q: VecDeque<String>,
    frame_fly: VecDeque<usize>,
    /// lines sent outside a job and a frame (a jog, Home, the console) that wait for their answer: (length, when). Theirs
    /// come before the job's, and one of them counted as a job line's
    side: VecDeque<(usize, f64)>,
    /// when an answer last came in
    answered: f64,
    /// a refused line ended the last job, and the board still works off the lines it had: since when it wasn't seen idle.
    /// Their answers would count as the next job's
    refused: Option<f64>,
    /// mm per unit of the positions it reports ($13 = 1: inches), as it last said; the settings are read anew now and then
    unit: f64,
    /// the page pauses the job itself the moment its tab is hidden (Web Serial): what it was told to send
    #[cfg(target_arch = "wasm32")]
    hide_bytes: &'static [u8],
    hand: HandBeam,
    /// $32 may be 0: the board said so, or it was changed since and the board hasn't said yet (closing the tab, the warning)
    laser_mode_off: bool,
    /// the board itself said $32=0 and nothing has changed it since (Pause: its byte would switch the beam on otherwise)
    said_mode_off: bool,
    /// this board has listed its settings since it was connected (`settings` is emptied to read them again)
    lists: bool,
    /// Marlin: oks still owed for lines sent beside the job (pause / resume), and the last line that switched the
    /// laser on (sent again on resume, after the pause's M5)
    side_oks: usize,
    last_on: String,
    /// every line of the job that switched the laser, with its number: which one the machine had reached (`lit`)
    switches: Vec<(usize, String)>,
    /// paused by a sleep: the beam went off with a line of its own, and Resume switches it back
    dark: bool,
    /// the controller speaks Marlin (Machine Settings › Controller): no reset / $$ / ? status; one line per ok,
    /// M114 for the position, G91 G0 jogs, G28 home, M410 stop
    pub marlin: bool,
    /// an xTool S1 over USB (Machine Settings › Controller): `?` answers `MPos:x,y,z,u`, `M108` stops, `M22` pauses,
    /// `M222 S<n>` reports the state, `M53` the lid; no reset, no `$` commands (docs/research/xtool-s1.md, UNVERIFIED)
    pub xtool: bool,
    /// the S1's job: its own line-by-line queue (gcarve's streamer squeezes out spaces and takes M6 for a tool change)
    xq: VecDeque<String>,
    x_acked: usize,
    x_total: usize,
    /// an xTool F1 on old firmware over TCP 8780 (with `xtool` set): GRBL-like lines, BeamInk's `$L` … `$P` session,
    /// several lines in flight (GRBL's 127-character count), no status or position, Stop = `G0 S0` + HTTP
    /// `/processing/stop` on 8080 (docs/research/xtool-network.md §3, UNVERIFIED by GBurn)
    pub f1: bool,
    /// the F1's infrared source (`M114 S2`) instead of the blue diode (`M114 S1`)
    pub f1_ir: bool,
    f1_host: String,
    /// the F1's lines in flight (their lengths) and the job time of its last ok
    x_fly: VecDeque<usize>,
    x_ok_at: f64,
    /// Disconnect pressed while the laser was busy: seconds since the Stop went out, waiting for a sign that it arrived
    leaving: Option<f64>,
    /// when `tick` last looked whether the computer had slept (`asleep`; the browser: the wall clock)
    nap: Option<f64>,
    #[cfg(test)]
    nap_test: f64,
    /// (it was only Stop: the connection stays)
    stay: bool,
    stop_ok: bool,
}

/// seconds a controller has to show that it got the Stop, before GBurn lets go of it
const LEAVE: f64 = 1.5;
/// … and when it stays connected: a board that starts anew on a reset takes a moment longer
const STAY: f64 = 3.0;
const SLEPT: &str = "The job is paused: the computer was asleep. Check the laser and the material first, then press Resume or Stop";
/// seconds without a word from a GRBL board in the middle of a job
const SILENT: f64 = 5.0;
/// the same for boards that say nothing during a long cut
const SILENT_LONG: f64 = 60.0;
/// nothing has come from this port yet
pub const UNHEARD: &str = "The port is open, but no answer from a laser: is it switched on, is this its port, and is the baud rate right (Machine Settings › Controller, mostly 115200)?";
pub const STOP_UNSURE: &str = "Couldn't confirm the Stop: check that the laser has stopped. If not, use its own Stop or E-stop, or switch it off";

/// A port or USB device the user may not open: on Linux that is the dialout group (serial) or a udev rule (galvo).
#[cfg(not(target_arch = "wasm32"))]
pub fn access_hint(e: String) -> String {
    if cfg!(target_os = "linux") && (e.contains("ermission") || e.contains("EACCES") || e.contains("Access denied")) {
        format!("{e}. {LINUX_SERIAL_HINT}; a galvo (9588:9899) or a K40 (1a86:5512) needs a udev rule (see the manual's Connect page)")
    } else {
        e
    }
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(flags: u32) -> u32;
    fn QueryUnbiasedInterruptTime(t: *mut u64) -> i32;
    fn GetTickCount64() -> u64;
}

/// While a job runs the computer mustn't sleep: a sleeping PC or Mac drops the USB link mid-burn (a common forum
/// report). Windows: SetThreadExecutionState (ES_CONTINUOUS | ES_SYSTEM_REQUIRED); Mac: `caffeinate -i -w` our pid;
/// Linux: `systemd-inhibit` holding a `tail --pid` that ends with us (no systemd = nothing, quietly).
#[cfg(not(target_arch = "wasm32"))]
fn keep_awake(on: bool) {
    static AWAKE: std::sync::Mutex<Option<Option<std::process::Child>>> = std::sync::Mutex::new(None);
    let Ok(mut g) = AWAKE.lock() else { return };
    if g.is_some() == on {
        return;
    }
    if on {
        #[cfg(windows)]
        unsafe {
            SetThreadExecutionState(0x8000_0001);
        }
        #[cfg(target_os = "macos")]
        let child = std::process::Command::new("/usr/bin/caffeinate").args(["-i", "-w", &std::process::id().to_string()]).spawn().ok();
        #[cfg(target_os = "linux")]
        let child = std::process::Command::new("systemd-inhibit")
            .args(["--what=sleep:idle", "--who=GBurn", "--why=A laser job is running", "tail", &format!("--pid={}", std::process::id()), "-f", "/dev/null"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok();
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let child = None;
        *g = Some(child);
    } else {
        #[cfg(windows)]
        unsafe {
            SetThreadExecutionState(0x8000_0000);
        }
        if let Some(Some(mut c)) = g.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Default for Laser {
    fn default() -> Self {
        Laser {
            ruida: None,
            #[cfg(not(target_arch = "wasm32"))]
            serial: None,
            #[cfg(not(target_arch = "wasm32"))]
            link_age: 0.0,
            interrupted: false,
            web_usb: false,
            told_silent: false,
            open_for: 0.0,
            unsure: None,
            #[cfg(not(target_arch = "wasm32"))]
            reopen_in: None,
            #[cfg(target_arch = "wasm32")]
            web_opening: false,
            #[cfg(target_arch = "wasm32")]
            web_age: 0.0,
            #[cfg(target_arch = "wasm32")]
            web_retried: false,
            #[cfg(target_arch = "wasm32")]
            web_ruida: None,
            #[cfg(not(target_arch = "wasm32"))]
            galvo: None,
            #[cfg(not(target_arch = "wasm32"))]
            k40: None,
            #[cfg(not(target_arch = "wasm32"))]
            m1: None,
            bed: [600.0, 400.0],
            link: None,
            sim: false,
            status: MachineStatus::default(),
            rx: String::new(),
            log: VecDeque::new(),
            alert: None,
            streamer: GrblStreamer::default(),
            job: Job::None,
            last_poll: 0.0,
            heard: 0.0,
            s_max: 0.0,
            settings: Vec::new(),
            rescale: None,
            listed: false,
            asked: false,
            now: 0.0,
            job_started: 0.0,
            job_seconds: 0.0,
            sync: false,
            hold_off: false,
            z_from: None,
            z_back: 0.0,
            mirror: [None, None],
            swap: false,
            held: VecDeque::new(),
            frame_q: VecDeque::new(),
            frame_fly: VecDeque::new(),
            side: VecDeque::new(),
            answered: 0.0,
            refused: None,
            unit: 1.0,
            #[cfg(target_arch = "wasm32")]
            hide_bytes: b"",
            hand: HandBeam::default(),
            laser_mode_off: false,
            said_mode_off: false,
            lists: false,
            side_oks: 0,
            last_on: String::new(),
            switches: Vec::new(),
            dark: false,
            sent: 0,
            marlin: false,
            xtool: false,
            xq: VecDeque::new(),
            x_acked: 0,
            x_total: 0,
            f1: false,
            f1_ir: false,
            f1_host: String::new(),
            x_fly: VecDeque::new(),
            x_ok_at: 0.0,
            leaving: None,
            nap: None,
            #[cfg(test)]
            nap_test: 0.0,
            stay: false,
            stop_ok: true,
        }
    }
}

const LOG_LINES: usize = 3000;

fn trim_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// GRBL 1.1 settings a laser user meets (name, unit); others show by number only
pub fn setting_name(n: i32) -> (&'static str, &'static str) {
    match n {
        0 => ("Step pulse", "µs"),
        1 => ("Step idle delay", "ms"),
        2 => ("Step pulse invert", "mask"),
        3 => ("Direction invert", "mask"),
        4 => ("Invert step enable", "0/1"),
        5 => ("Invert limit pins", "0/1"),
        6 => ("Invert probe pin", "0/1"),
        10 => ("Status report", "mask"),
        11 => ("Junction deviation", "mm"),
        12 => ("Arc tolerance", "mm"),
        13 => ("Report in inches", "0/1"),
        20 => ("Soft limits", "0/1"),
        21 => ("Hard limits", "0/1"),
        22 => ("Homing cycle", "0/1"),
        23 => ("Homing direction invert", "mask"),
        24 => ("Homing feed", "mm/min"),
        25 => ("Homing seek", "mm/min"),
        26 => ("Homing debounce", "ms"),
        27 => ("Homing pull-off", "mm"),
        30 => ("Max laser power (S)", "S"),
        31 => ("Min laser power (S)", "S"),
        32 => ("Laser mode (keep 1)", "0/1"),
        100 => ("X steps per mm", "steps"),
        101 => ("Y steps per mm", "steps"),
        102 => ("Z steps per mm", "steps"),
        110 => ("X max rate", "mm/min"),
        111 => ("Y max rate", "mm/min"),
        112 => ("Z max rate", "mm/min"),
        120 => ("X acceleration", "mm/s²"),
        121 => ("Y acceleration", "mm/s²"),
        122 => ("Z acceleration", "mm/s²"),
        130 => ("X max travel", "mm"),
        131 => ("Y max travel", "mm"),
        132 => ("Z max travel", "mm"),
        _ => ("", ""),
    }
}

impl Laser {
    /// the browser's port chooser is up or the port is being opened (never on the desktop)
    pub fn opening(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            self.web_opening
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.reopen_in.is_some()
    }
    pub fn connected(&self) -> bool {
        self.link.is_some() || self.is_ruida() || self.is_galvo() || self.is_k40() || self.is_m1()
    }
    pub fn is_m1(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.m1.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_m1(&mut self, host: &str) -> Result<(), String> {
        self.disconnect();
        self.m1 = Some(crate::m1_link::M1::connect(host));
        Ok(())
    }
    pub fn is_k40(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.k40.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_k40(&mut self, usb: Box<dyn crate::k40_link::Ch341>, bed: [f64; 2], chip: u16) {
        self.disconnect();
        self.k40 = Some(K40::new(usb, bed, chip));
    }
    /// why this laser can't start or frame now
    pub fn not_ready(&self, cmd: &str) -> Option<&'static str> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.k40.as_ref().is_some_and(|k| k.lost) {
                return Some("Not moved: after the Stop nobody knows where the head is. Press Home first");
            }
            if cmd == "start" && self.galvo.as_ref().is_some_and(|g| g.phase == GPhase::Init) {
                return Some("The galvo is still being set up: press Start again in a moment");
            }
        }
        let _ = cmd;
        None
    }
    pub fn is_galvo(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.galvo.is_some()
        }
        #[cfg(target_arch = "wasm32")]
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_galvo(&mut self, usb: Box<dyn crate::galvo_link::Usb>, opts: gburn_core::galvo::GalvoOptions, cor: Option<&gburn_core::galvo::CorTable>, bed: [f64; 2]) {
        self.disconnect();
        self.bed = bed;
        self.galvo = Some(Galvo::new(usb, opts, cor));
    }
    #[cfg(not(target_arch = "wasm32"))]
    pub fn start_galvo(&mut self, l: &gburn_core::galvo::ListBuilder, now: f64) {
        if let Some(g) = &mut self.galvo {
            if g.phase == GPhase::Init {
                self.alert = Some("The galvo is still being set up: press Start again in a moment".into());
                return;
            }
            g.start(l, now);
        }
    }
    pub fn is_ruida(&self) -> bool {
        self.ruida.is_some()
    }
    /// the bed size a Ruida controller reported (mm), once both axes are in
    pub fn controller_bed(&self) -> Option<[f64; 2]> {
        self.ruida.as_ref().filter(|r| r.bed.0 > 0 && r.bed.1 > 0).map(|r| [r.bed.0 as f64 / 1000.0, r.bed.1 as f64 / 1000.0])
    }
    /// a Ruida's motion settings once all are in and plausible: (cutting accel, engrave accel = X max accel, [X, Y max speed])
    /// in mm/s² and mm/s. The addresses are MeerK40t's emulator's, unverified on a real controller, so the app only offers them.
    pub fn controller_motion(&self) -> Option<(f64, f64, [f64; 2])> {
        let r = self.ruida.as_ref()?;
        let get = |m: u16| r.settings.iter().find(|(a, _)| *a == m).map(|(_, v)| *v as f64 / 1000.0);
        let [vx, vy, ax, ay, cut] = gburn_core::ruida::MOTION_SETTINGS.map(get);
        let (vx, vy, ax, cut) = (vx?, vy?, ax?, cut.filter(|c| *c > 0.0).or(ax.zip(ay).map(|(x, y)| x.min(y)))?);
        let ok = |v: f64, lo: f64, hi: f64| (lo..=hi).contains(&v);
        (ok(vx, 10.0, 5000.0) && ok(vy, 10.0, 5000.0) && ok(ax, 100.0, 100_000.0) && ok(cut, 100.0, 100_000.0)).then_some((cut, ax, [vx, vy]))
    }
    /// a GRBL link (serial, Web Serial or the simulator)
    pub fn is_grbl(&self) -> bool {
        self.link.is_some() && !self.marlin && !self.xtool
    }
    /// a G-code link of either kind (GRBL family or Marlin): frames and streams the same way
    pub fn is_gcode(&self) -> bool {
        self.link.is_some()
    }
    /// what `$$` answered, by number
    pub fn settings(&self) -> &[(i32, f64)] {
        &self.settings
    }
    pub fn read_settings(&mut self) {
        // GRBL refuses `$$` while it moves, and the refusal counted as the job's: the job died of opening this box
        if matches!(self.job, Job::Running | Job::Paused) {
            return self.note("The settings can't be read during a job");
        }
        self.settings.clear(); // (`laser_mode_off` stays: refused while the laser moves, $32=0 would be forgotten)
        self.send_line("$$");
    }
    /// `$n=value`; not while a job runs (GRBL refuses it then anyway)
    /// false = refused
    pub fn write_setting(&mut self, n: i32, v: f64) -> bool {
        if self.job == Job::Running || self.job == Job::Paused {
            self.note("Settings can't change during a job");
            return false;
        }
        let line = format!("${n}={}", trim_num(v));
        if self.wait_for_frame() {
            return false;
        }
        self.may_rescale(&line);
        self.send_line(&line);
        match self.settings.iter_mut().find(|(k, _)| *k == n) {
            Some(s) => s.1 = v,
            None => self.settings.push((n, v)),
        }
        true
    }
    /// `line` may change $30, the S value for full power. GRBL can refuse it, so the controller's own word counts: `tick`
    /// asks for the settings once it stands idle, and nothing fires before it has answered
    fn may_rescale(&mut self, line: &str) {
        let l = line.to_uppercase().replace(' ', "");
        // (a board that has never listed a setting doesn't know `$$`: waiting for it would hold Start back for good)
        if self.is_grbl() && (l.starts_with("$30=") || l.starts_with("$RST") || (l.starts_with("$32=") || l.starts_with("$13=")) && self.lists) {
            (self.rescale, self.listed, self.asked) = (Some(self.now), false, false);
        }
        if l.starts_with("$32=") || l.starts_with("$RST") {
            // (typed back on, it counts as on when the board says so)
            self.laser_mode_off |= l.starts_with("$RST") || l[4..].parse::<f64>().ok() == Some(0.0);
            self.said_mode_off &= l.starts_with("$32=") && l[4..].parse::<f64>().ok() == Some(0.0); // (0 again: no change)
        }
    }
    /// see `Link::settle`; without a link: a moment, for the bytes on their way
    #[cfg(test)]
    pub fn settle(&mut self) {
        match &mut self.link {
            Some(l) => l.settle(),
            None => std::thread::sleep(std::time::Duration::from_millis(5)),
        }
    }
    pub fn rescaling(&self) -> bool {
        self.rescale.is_some()
    }
    /// A frame's lines are on their way: GRBL refuses a jog or a `$` line now, and the rest of the frame goes with it, its
    /// beam-off line too; anything it does take would run in the middle of the frame, with the frame's beam on
    fn wait_for_frame(&mut self) -> bool {
        let f = !self.frame_q.is_empty() || !self.frame_fly.is_empty();
        if f {
            self.alert = Some("The frame is still running: wait until it is done, or press Stop".into());
        }
        f
    }
    pub fn name(&self) -> String {
        #[cfg(not(target_arch = "wasm32"))]
        if self.galvo.is_some() {
            return "Galvo".into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.k40.is_some() {
            return "K40".into();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return format!("xTool M1 at {}", m.host);
        }
        if let Some(r) = &self.ruida {
            return format!("Ruida {}", r.opts.bed[0]);
        }
        let n = self.link.as_ref().map(|l| l.name()).unwrap_or_default();
        if self.marlin {
            n.replace("GRBL", "Marlin")
        } else {
            n
        }
    }
    /// The job state, whichever controller
    pub fn job_state(&self) -> Job {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return match g.phase {
                GPhase::Init | GPhase::Idle => Job::None,
                GPhase::Sending | GPhase::Running => Job::Running,
                GPhase::Paused => Job::Paused,
                GPhase::Done => Job::Done,
                GPhase::Failed => Job::Failed,
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return match m.phase {
                Phase::Idle => Job::None,
                Phase::Sending | Phase::Running => Job::Running,
                Phase::Paused => Job::Paused,
                Phase::Done => Job::Done,
                Phase::Failed => Job::Failed,
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return match k.phase {
                Phase::Idle => Job::None,
                Phase::Sending | Phase::Running => Job::Running,
                Phase::Paused => Job::Paused,
                Phase::Done => Job::Done,
                Phase::Failed => Job::Failed,
            };
        }
        if let Some(r) = &self.ruida {
            return match r.phase {
                Phase::Idle => Job::None,
                Phase::Sending | Phase::Running => Job::Running,
                Phase::Paused => Job::Paused,
                Phase::Done => Job::Done,
                Phase::Failed => Job::Failed,
            };
        }
        self.job
    }
    /// "Idle" / "Run" / "Alarm"… and whether the controller has answered yet
    pub fn state_text(&self) -> (String, bool) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return (g.state_text().to_string(), g.phase != GPhase::Init);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return (k.state_text().to_string(), true);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return (m.state_text().to_string(), true);
        }
        if let Some(r) = &self.ruida {
            return (r.state_text().to_string(), r.seen);
        }
        (self.status.state.clone(), self.status.valid)
    }
    pub fn log_lines(&self) -> &VecDeque<String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return &g.log;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return &k.log;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return &m.log;
        }
        if let Some(r) = &self.ruida {
            return &r.log;
        }
        &self.log
    }

    pub fn connect_ruida(&mut self, ip: &str, opts: gburn_core::ruida::RdOptions) -> Result<(), String> {
        self.disconnect();
        self.ruida = Some(Ruida::connect(ip, opts)?);
        Ok(())
    }
    /// The browser: a Ruida's USB port through Web Serial (from the Connect click; the port chooser opens)
    #[cfg(target_arch = "wasm32")]
    pub fn connect_ruida_webserial(&mut self, opts: gburn_core::ruida::RdOptions) -> Result<(), String> {
        if !gcarve_ui::webserial::supported() {
            return Err("this browser has no Web Serial: use Chrome, Edge or Brave on a computer, or the desktop app".into());
        }
        self.disconnect();
        gcarve_ui::webserial::open_hardware_flow(115_200);
        (self.web_opening, self.web_ruida) = (true, Some(opts));
        self.note("Pick the laser's USB port in the browser's list…");
        Ok(())
    }
    /// The Ruida's own USB port (the first FTDI serial port)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_ruida_usb(&mut self, opts: gburn_core::ruida::RdOptions) -> Result<(), String> {
        self.disconnect();
        self.ruida = Some(Ruida::connect_usb("", opts)?);
        Ok(())
    }
    /// Start a Ruida job (the unswizzled command stream)
    pub fn start_rd(&mut self, commands: &[u8], now: f64) {
        if let Some(r) = &mut self.ruida {
            r.start(commands, now);
        }
    }

    /// The simulated laser: a bed of `bed` mm, moving at `rapid` mm/s, homed already (no alarm to clear).
    pub fn connect_sim(&mut self, bed: [f64; 2], rapid: f64) {
        self.attach(
            Box::new(Sim(GrblSim::new(SimConfig {
                travel: gcarve_core::gcode::Vec3 { x: bed[0] / MM_PER_IN, y: bed[1] / MM_PER_IN, z: 1.0 },
                rapid_ipm: rapid * 60.0 / MM_PER_IN,
                homing_required: false,
                probe_z: f64::NAN,
                probe_tilt: [0.0, 0.0],
                count_down: false,
            }))),
            true,
        );
    }

    /// GRBL over the network: "host" or "host:port" (Telnet 23); the browser goes through GBurn Link.
    pub fn connect_tcp(&mut self, addr: &str) -> Result<(), String> {
        let full = if self.f1 && !addr.contains(':') { format!("{addr}:8780") } else { addr.to_string() };
        let addr = full.as_str();
        self.f1_host = addr.split(':').next().unwrap_or("").to_string();
        #[cfg(not(target_arch = "wasm32"))]
        let link: Box<dyn Link> =
            Box::new(Paced::new(Box::new(Tcp::open(addr).map_err(|e| if self.f1 { format!("{e} (xTool firmware 40.51 and later closed port 8780: GBurn only reaches an F1 on older firmware)") } else { e })?)));
        #[cfg(target_arch = "wasm32")]
        let link: Box<dyn Link> = {
            let (host, port) = addr.split_once(':').unwrap_or((addr, "23"));
            Box::new(WsTcp { ws: crate::ruida_link::Ws::open(&format!("ws://127.0.0.1:7451/tcp?host={host}&port={port}"))?, addr: addr.to_string(), early: Vec::new() })
        };
        self.attach(link, false);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn connect_serial(&mut self, path: &str, baud: u32) -> Result<(), String> {
        let s = Serial::open(path, baud, !self.xtool)?; // xTool's own LightBurn profile opens with DTR off
        self.attach(Box::new(Paced::new(Box::new(s))), false);
        self.serial = Some((path.to_string(), baud));
        self.link_age = 0.0;
        Ok(())
    }

    pub(crate) fn attach(&mut self, link: Box<dyn Link>, sim: bool) {
        self.disconnect();
        self.link = Some(link);
        self.sim = sim;
        (self.web_usb, self.told_silent, self.open_for, self.unsure) = (false, false, 0.0, None);
        // the last machine's $30 and settings aren't this one's
        self.s_max = 0.0;
        self.settings.clear();
        self.rescale = None;
        self.z_from = None;
        self.note(&format!("Connected to {}", self.name()));
        if self.marlin {
            self.send_line("M115"); // the firmware's name and features
            return;
        }
        if self.f1 {
            self.status.state = "Idle".into(); // the F1 reports nothing on 8780: ready once it took the connection
            return;
        }
        if self.xtool {
            self.send_line("?"); // the position; nothing that resets or homes
            return;
        }
        // its answers are counted from the first line on: counted from the first Start, a frame still going round filled
        // the controller's buffer and the job was sent on top
        if let Some(l) = &mut self.link {
            l.pace(grbl::RX_BUFFER - 1);
        }
        // GRBL answers a soft reset with its banner; then ask for the settings ($30 = full power S value)
        self.realtime(grbl::RESET);
        self.send_line("$$");
    }

    /// The browser: show the port chooser (must be called from the Connect click) and attach once it opens.
    #[cfg(target_arch = "wasm32")]
    pub fn connect_webserial(&mut self, baud: u32) -> Result<(), String> {
        if !gcarve_ui::webserial::supported() {
            return Err("this browser has no Web Serial: use Chrome or Edge on a computer, or the desktop app".into());
        }
        self.disconnect();
        gcarve_ui::webserial::open_paced(baud);
        self.web_opening = true;
        self.web_retried = false;
        self.note("Pick the laser's USB port in the browser's list…");
        Ok(())
    }

    /// see `refused`
    pub fn works_off(&self) -> bool {
        self.refused.is_some()
    }
    pub fn disconnect(&mut self) {
        self.hand = HandBeam::default();
        self.refused = None;
        self.lists = false;
        (self.laser_mode_off, self.said_mode_off) = (false, false);
        #[cfg(not(target_arch = "wasm32"))]
        keep_awake(false);
        #[cfg(target_arch = "wasm32")]
        let web_port = self.web_ruida.take().is_some() | std::mem::take(&mut self.web_opening) || self.link.is_some() || self.ruida.is_some();
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(mut g) = self.galvo.take() {
            g.stop();
            if g.error.starts_with(STOP_UNSURE) {
                self.alert = Some(STOP_UNSURE.into()); // (went with the link: Quit closed GBurn without a word)
            }
            self.log.extend(g.log.drain(..));
            self.note("Disconnected from the galvo");
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(mut m) = self.m1.take() {
            if matches!(m.phase, Phase::Sending | Phase::Running) {
                m.stop();
                // straight out on its own thread: the link's queue waits behind a status request still on its way
                let host = m.host.clone();
                let (tx, sent) = std::sync::mpsc::channel();
                std::thread::spawn(move || tx.send(crate::m1_link::http(&host, "GET", "/cnc/data?action=stop", &[], 3).is_ok_and(|r| r.0 / 100 == 2)));
                // a quit right after this would end the thread before the request is out
                if sent.recv_timeout(std::time::Duration::from_secs(1)) != Ok(true) {
                    self.alert = Some(STOP_UNSURE.into());
                }
            }
            self.log.extend(m.log.drain(..));
            self.note("Disconnected from the M1");
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(mut k) = self.k40.take() {
            k.stop();
            if k.error == STOP_UNSURE {
                self.alert = Some(STOP_UNSURE.into());
            }
            self.log.extend(k.log.drain(..));
            self.note("Disconnected from the K40");
        }
        if let Some(mut r) = self.ruida.take() {
            r.stop();
            r.tick(f64::MAX); // the stop goes out
            self.log.extend(r.log.drain(..));
            #[cfg(not(target_arch = "wasm32"))]
            wait_a_little(std::thread::spawn(move || drop(r)));
            self.note("Disconnected from the Ruida");
        }
        if self.link.is_some() {
            if self.f1 {
                self.send_line("G0 S0"); // BeamInk's safe line on close
            } else if self.xtool {
                if matches!(self.job, Job::Running | Job::Paused) {
                    self.send_line("M108");
                }
            } else if self.marlin {
                if let Some(l) = &mut self.link {
                    l.drop_queued(true);
                    l.pace(0);
                }
                if !self.stop_ok || self.busy() {
                    self.send_line("M410"); // the moves it already holds
                }
                self.send_lines(&["M5".into(), "M107".into(), "G90".into()]);
            } else {
                self.realtime(grbl::RESET);
            }
            self.note("Disconnected");
        }
        // the port closes last: closed first, the reset / stop above never went out and the job's last lines burnt on
        #[cfg(target_arch = "wasm32")]
        if web_port {
            gcarve_ui::webserial::close();
            self.hide_bytes = b"";
        }
        self.link = None;
        self.status = MachineStatus::default();
        self.unit = 1.0;
        self.streamer.stop();
        self.frame_q.clear();
        self.frame_fly.clear();
        self.side.clear();
        self.job = Job::None;
        self.rx.clear();
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.serial = None;
            self.reopen_in = None;
        }
        if self.leaving.take().is_some() && !std::mem::replace(&mut self.stop_ok, true) {
            self.note("No sign from the laser that the Stop arrived");
            self.alert = Some(STOP_UNSURE.into());
        }
    }
    fn busy(&self) -> bool {
        matches!(self.job_state(), Job::Running | Job::Paused) || self.moving()
    }
    /// The app still has part of the job to send: nothing goes on by itself after a sleep or a hidden tab. (A controller
    /// that has the whole job runs it without the computer.)
    fn sending(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.galvo.is_some() || self.k40.is_some() || self.m1.is_some() {
            return self.galvo.as_ref().is_some_and(|g| g.phase == GPhase::Sending) || self.k40.as_ref().is_some_and(|k| k.phase == Phase::Sending);
        }
        match &self.ruida {
            Some(r) => r.phase == Phase::Sending,
            None => self.job == Job::Running && !self.sim,
        }
    }
    /// The computer slept in the middle of a job (a closed lid; `keep_awake` stops the rest): hold it, whoever comes back
    /// must look at the laser first
    fn wake(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        let woke = {
            #[allow(unused_mut)]
            let mut t = asleep();
            #[cfg(test)]
            {
                t += self.nap_test;
            }
            slept(&mut self.nap, t)
        };
        // the browser has no such clock: 5 s without a tick in a tab that is in view
        #[cfg(target_arch = "wasm32")]
        let woke = {
            let t = js_sys::Date::now() / 1000.0;
            self.nap.replace(t).is_some_and(|l| t - l > 5.0) && !self.link.as_ref().is_some_and(|l| l.paced()) // that one looks for itself
        };
        if !woke {
            return;
        }
        self.interrupted = true;
        if self.sending() {
            if let Some(l) = &mut self.link {
                l.hold(true);
            }
            match &mut self.ruida {
                Some(r) => r.pause_all(),
                None => self.pause(),
            }
            self.go_dark();
            self.note("Paused: the computer was asleep");
            self.alert = Some(SLEPT.into());
        } else if !self.frame_q.is_empty() {
            self.stop();
            self.alert = Some("Frame stopped: the computer was asleep".into());
        } else if let Some(l) = &mut self.link {
            l.hold(self.job == Job::Paused); // nothing was going on, or it waits for Resume already
        }
    }
    /// After a sleep the beam goes off by a line of its own as well: a board that stood idle may take no notice of the hold
    fn go_dark(&mut self) {
        self.dark = !self.xtool && self.link.is_some();
        if self.dark && self.is_grbl() {
            self.send_line("M5");
            self.side_oks += 1;
        }
    }
    /// The line that switched the laser on, as far as the machine has got (None = off there). GRBL: without its S, which
    /// the board still knows (the job's lines repeat it only when it changes).
    fn lit(&self) -> Option<String> {
        let (_, l) = self.switches.iter().rev().find(|(n, _)| *n < self.streamer.acked())?;
        let m: String = l.chars().skip(1).take_while(char::is_ascii_digit).collect();
        (m != "5" && m != "107").then(|| if self.is_grbl() { format!("M{m}") } else { l.clone() })
    }
    pub fn leaving(&self) -> bool {
        self.leaving.is_some()
    }
    /// Disconnect: a busy laser is stopped first and has `LEAVE` seconds to show that the Stop arrived (`tick` goes on
    /// from there). The galvo, K40 and M1 stop as they disconnect.
    pub fn leave(&mut self) {
        if self.leaving() {
            // Stop, then Disconnect: at least a second more, the sign may be on its way
            (self.stay, self.leaving) = (false, self.leaving.map(|t| t.min(LEAVE - 1.0)));
            return;
        }
        if !(self.is_gcode() || self.is_ruida()) || !self.busy() {
            return self.disconnect();
        }
        self.stop();
        (self.leaving, self.stop_ok, self.stay) = (Some(0.0), false, false);
        self.alert = Some("Stopping the laser, then disconnecting…".into());
    }
    /// The Stop button: the same check, and the connection stays. (The F1 never says whether it stopped.)
    pub fn stop_checked(&mut self) {
        let check = (self.is_gcode() || self.is_ruida()) && !self.f1 && self.busy();
        self.stop();
        if check && !self.leaving() {
            (self.leaving, self.stop_ok, self.stay) = (Some(0.0), false, true);
        }
    }
    /// `leave` for a quit, which has no frames to come: waits; false = no sign that the laser stopped (`alert` says so)
    #[cfg(not(target_arch = "wasm32"))]
    pub fn leave_now(&mut self, now: f64) -> bool {
        self.leave();
        let t0 = std::time::Instant::now();
        let mut last = 0.0;
        while self.leaving() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            let t = t0.elapsed().as_secs_f64();
            self.tick(now + t, t - std::mem::replace(&mut last, t));
        }
        self.alert.as_deref() != Some(STOP_UNSURE)
    }

    fn note(&mut self, s: &str) {
        self.log.push_back(s.to_string());
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
    }

    /// One line to the controller (logged as "> line").
    pub fn send_line(&mut self, line: &str) {
        if let Some(l) = &mut self.link {
            l.send(format!("{line}\n").as_bytes());
            self.note(&format!("> {line}"));
            // (the S1's question and its cancel / pause answer in words, not with an ok)
            let words = !self.f1 && (line == "?" || line.starts_with("M108") || line.starts_with("M22 "));
            if (self.is_grbl() || self.marlin || self.xtool && !words) && !matches!(self.job, Job::Running | Job::Paused) {
                self.side.push_back((line.len() + 1, self.now));
            }
        }
    }
    /// a line from the console or a macro
    pub fn typed_line(&mut self, line: &str) {
        if self.wait_for_frame() {
            return;
        }
        self.may_rescale(line);
        self.hand.line(line);
        if line.to_uppercase().contains(['Z', 'H']) {
            self.z_moved(); // Z, or homing: the user's own doing
        }
        self.send_line(line);
    }
    /// GRBL: jog one other axis (Z focus, A rotary) by `d` (mm or degrees)
    pub fn jog_axis(&mut self, axis: char, d: f64, feed: f64) {
        if self.wait_for_frame() {
            return;
        }
        if axis == 'Z' {
            self.z_moved();
        }
        if self.marlin {
            return self.send_lines(&["G91".into(), format!("G0 {axis}{d:.3} F{feed:.0}"), "G90".into()]);
        }
        if self.is_grbl() {
            self.send_line(&format!("$J=G91 G21 {axis}{d:.3} F{feed:.0}"));
        }
    }
    /// GRBL: cancel a jog in progress (hold-to-move let go)
    pub fn jog_cancel(&mut self) {
        if self.is_grbl() {
            self.realtime(0x85);
        }
    }
    fn send_lines(&mut self, lines: &[String]) {
        for l in lines {
            self.send_line(l);
        }
    }
    /// how much the live Power override changes a job (100 = not at all), as last reported
    pub fn power_override(&self) -> i32 {
        if self.is_grbl() && self.status.valid {
            self.status.spindle_ov
        } else {
            100
        }
    }
    /// the head is on its way somewhere, as far as the controller has said
    pub fn moving(&self) -> bool {
        !self.frame_q.is_empty() || !self.frame_fly.is_empty() || matches!(self.state_text().0.as_str(), "Run" | "Jog" | "Hold:0" | "Hold:1")
    }
    /// How far (mm) Z stands from where the last job began, when that job was stopped part way through its Z steps and Z
    /// hasn't been moved since: the next one starts by going back, or its steps would add up.
    pub fn z_left(&mut self) -> Option<f64> {
        let d = self.z_from.filter(|_| self.is_grbl() && self.status.valid)? - self.status.wpos().z;
        self.z_back = if d.abs() > 0.01 { d } else { 0.0 };
        (self.z_back != 0.0).then_some(self.z_back)
    }
    /// Z is somewhere else on purpose, or no longer known
    pub fn z_moved(&mut self) {
        self.z_from = None;
    }
    pub fn realtime(&mut self, b: u8) {
        if let Some(l) = &mut self.link {
            l.send(&[b]);
        }
    }

    pub fn home(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            let (bx, by) = (self.bed[0] / 2.0, self.bed[1] / 2.0);
            let here = g.pos_mm(self.bed);
            return g.jog(bx - here.x, by - here.y, self.bed); // the field's centre
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            return k.home();
        }
        if self.is_m1() {
            self.alert = Some("The M1 homes by itself at each job".into());
            return;
        }
        if let Some(r) = &mut self.ruida {
            return r.home();
        }
        if self.wait_for_frame() {
            return;
        }
        if self.f1 {
            // a galvo has no home: the mirrors to the field's centre, beam off
            let c = format!("G0 X{:.3} Y{:.3}", self.bed[0] / 2.0, self.bed[1] / 2.0);
            return self.send_lines(&self.f1_session(vec![c]));
        }
        self.z_moved(); // $H takes Z along
        self.send_line(if self.xtool {
            "M111 S3" // X / Y (ha-xtool, MIT; UNVERIFIED over USB)
        } else if self.marlin {
            "G28 X Y"
        } else {
            "$H"
        });
    }
    pub fn unlock(&mut self) {
        self.send_line("$X");
    }
    /// relative jog, mm, at `feed` mm/min; the laser is off in jogs
    /// GRBL on a real link that hasn't said a word yet: the wrong port or speed, or a laser that is off
    pub fn unheard(&self) -> bool {
        self.is_grbl() && !self.f1 && !self.sim && !self.status.valid
    }
    /// a slow board: it says after all that the Stop arrived
    fn late_stop(&mut self) {
        if self.unsure.take().is_some() {
            self.alert = Some("The laser has confirmed the Stop now".into());
        }
    }
    pub fn jog(&mut self, dx: f64, dy: f64, feed: f64) {
        if self.unheard() {
            self.alert = Some(UNHEARD.into());
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            return g.jog(dx, dy, self.bed);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            return k.jog(dx, dy);
        }
        if self.is_m1() {
            self.alert = Some("Jogging isn't available on the M1 from GBurn (its single commands aren't confirmed)".into());
            return;
        }
        if let Some(r) = &mut self.ruida {
            if !r.pos_known() {
                self.alert = Some(if r.error.is_empty() { "The controller hasn't said where the head is yet: try again in a moment".into() } else { r.error.clone() });
            }
            return r.jog(dx, dy);
        }
        if self.wait_for_frame() {
            return;
        }
        let (dx, dy) = (if self.mirror[0].is_some() { -dx } else { dx }, if self.mirror[1].is_some() { -dy } else { dy });
        let (dx, dy) = if self.swap { (dy, dx) } else { (dx, dy) };
        if self.f1 {
            return self.send_lines(&self.f1_session(vec!["G91".into(), format!("G0 X{dx:.3} Y{dy:.3}"), "G90".into()]));
        }
        if self.xtool {
            // a G1 at S0 with no M4 in force: beam off (LightBurn frames an S1 the same way)
            return self.send_lines(&["G91".into(), format!("G1 X{dx:.3} Y{dy:.3} S0 F{feed:.0}"), "G90".into()]);
        }
        if self.marlin {
            return self.send_lines(&["G91".into(), format!("G0 X{dx:.3} Y{dy:.3} F{feed:.0}"), "G90".into()]);
        }
        self.send_line(&format!("$J=G91 G21 X{dx:.3} Y{dy:.3} F{feed:.0}"));
    }
    /// The head to a bed point, beam off: an absolute move, so a second click or one during a jog ends at the same place
    pub fn go_to(&mut self, p: gburn_core::Pt, feed: f64) {
        if let Some(r) = self.ruida.as_mut().filter(|r| r.pos_known()) {
            return r.go_to(p);
        }
        if !self.is_gcode() || self.unheard() {
            let (x, y) = self.pos_mm();
            return self.jog(p.x - x, p.y - y, feed);
        }
        // (an F1 never says where it is, and needn't for this)
        if !self.pos_known() && !self.f1 {
            self.alert = Some("Not moved: the laser hasn't said where its head is".into());
            return;
        }
        if self.wait_for_frame() {
            return;
        }
        let (a, b) = (self.mirror[0].map_or(p.x, |w| w - p.x), self.mirror[1].map_or(p.y, |h| h - p.y));
        let (a, b) = if self.swap { (b, a) } else { (a, b) };
        if self.marlin {
            return self.send_lines(&["G90".into(), format!("G0 X{a:.3} Y{b:.3} F{feed:.0}")]);
        }
        if self.f1 {
            return self.send_lines(&self.f1_session(vec![format!("G0 X{a:.3} Y{b:.3}")]));
        }
        if self.xtool {
            return self.send_lines(&["G90".into(), format!("G1 X{a:.3} Y{b:.3} S0 F{feed:.0}")]);
        }
        self.send_line(&format!("$J=G90 G21 X{a:.3} Y{b:.3} F{feed:.0}"));
    }
    /// run `pts` (a box or the design's hull) with the beam off, or at S `s` on a G-code laser; then `back` (beam off
    /// for sure): a job from the current position starts where the head stands
    pub fn frame_path(&mut self, pts: &[gburn_core::Pt], feed: f64, s: f64, back: Option<gburn_core::Pt>) {
        if pts.len() < 2 {
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            if g.phase == GPhase::Init {
                self.alert = Some("The galvo is still being set up: press Frame again in a moment".into());
                return;
            }
            return g.frame(pts, self.bed, self.job_started);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            return k.frame(pts);
        }
        if self.is_m1() {
            self.alert = Some("Frame isn't available on the M1 from GBurn: check the placement with xTool's camera view or Simulate".into());
            return;
        }
        if let Some(rd) = &mut self.ruida {
            let pts: Vec<_> = pts.iter().copied().chain(back).collect(); // the beam is off all the way
            return rd.frame_path(&pts);
        }
        if self.f1 {
            // the box in M4 at the frame power (Machine Settings › % beam while framing; 0 = beam off, nothing shows)
            let (mx, my) = (self.mirror[0], self.mirror[1]);
            let body = pts
                .iter()
                .map(|p| (p, s))
                .chain(back.iter().map(|p| (p, 0.0)))
                .map(|(p, s)| {
                    let (a, b) = (mx.map_or(p.x, |w| w - p.x), my.map_or(p.y, |h| h - p.y));
                    let (a, b) = if self.swap { (b, a) } else { (a, b) };
                    format!("G1 X{a:.3} Y{b:.3} S{} F{feed:.0}", s.round())
                })
                .collect();
            self.frame_q.extend(self.f1_session(body));
            return self.feed_frame();
        }
        if self.xtool {
            // LightBurn's S1 frame: motors on, the red cross on, S0 moves, motors released (no M4: beam off)
            self.frame_q.extend(["M17 S1", "M106 S1", "G21 G90"].map(String::from));
            let (mx, my) = (self.mirror[0], self.mirror[1]);
            for p in pts.iter().chain(back.iter()) {
                let (a, b) = (mx.map_or(p.x, |w| w - p.x), my.map_or(p.y, |h| h - p.y));
                let (a, b) = if self.swap { (b, a) } else { (a, b) };
                self.frame_q.push_back(format!("G1 X{a:.3} Y{b:.3} S0 F6000"));
            }
            self.frame_q.push_back("M18".into());
            return self.feed_frame();
        }
        // through a queue of its own: a curved outline has more lines than a controller's input buffer holds, and what
        // doesn't fit is lost (garbled moves, or the M5 at the end)
        self.frame_q.push_back("M5".into());
        self.frame_q.extend(["G21".into(), "G90".into()]); // Marlin reads one command a line
        let (mx, my) = (self.mirror[0], self.mirror[1]);
        let to = |p: &gburn_core::Pt| {
            let (a, b) = (mx.map_or(p.x, |w| w - p.x), my.map_or(p.y, |h| h - p.y));
            let (a, b) = if self.swap { (b, a) } else { (a, b) };
            format!("G1 X{a:.3} Y{b:.3} F{feed:.0}")
        };
        let back = back.map(|p| to(&p));
        for (i, p) in pts.iter().enumerate() {
            let line = to(p);
            self.frame_q.push_back(line);
            if i == 0 && s > 0.0 {
                self.frame_q.push_back(format!("M3 S{s}")); // on at the first corner, constant power
            }
        }
        if s > 0.0 {
            self.frame_q.push_back("M5 S0".into());
        }
        self.frame_q.extend(back);
        self.feed_frame();
    }

    /// The frame's next lines, as many as the controller's buffer holds (Marlin, the S1: one at a time).
    fn feed_frame(&mut self) {
        while let Some(l) = self.frame_q.front() {
            let room = if self.marlin || self.xtool && !self.f1 { 0 } else { grbl::RX_BUFFER - 1 };
            if !self.frame_fly.is_empty() && self.frame_fly.iter().sum::<usize>() + l.len() + 1 > room {
                break;
            }
            let l = self.frame_q.pop_front().unwrap_or_default();
            if self.frame_fly.is_empty() && self.side.is_empty() {
                self.answered = self.now; // nothing was owed: the wait for this line's answer starts here
            }
            self.frame_fly.push_back(l.len() + 1);
            let n = self.side.len();
            self.send_line(&l);
            self.side.truncate(n); // (counted as the frame's)
        }
    }

    /// Start streaming a job (the explicit Start: the only way the beam comes on).
    pub fn start(&mut self, lines: &[String], now: f64) {
        if !self.connected() {
            return;
        }
        if self.refused.is_some() {
            self.alert = Some("Not started: the laser is still working off the lines it had before it refused one. Press Start again when it stands still, or Stop first".into());
            return;
        }
        // (the F1's M4 session ends with the beam off without an M5)
        if !self.f1 {
            self.hand.job(lines);
            if self.is_grbl() && lines.iter().rev().find(|l| bare(l).contains(|c: char| c.is_ascii_alphanumeric())).is_some_and(|l| m_words(l).iter().any(|m| matches!(m, 2 | 30))) {
                (self.hand.on, self.hand.typed) = (false, false); // program end: GRBL switches the beam off
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &mut self.m1 {
            return m.start(&lines.join("\n"), now);
        }
        if self.xtool {
            // a frame still going round ends here (the F1's with its beam off); what is still to be answered isn't the job's
            if !std::mem::take(&mut self.frame_q).is_empty() && self.f1 {
                self.send_line("G0 S0");
            }
            self.side_oks = self.side.drain(..).count() + self.frame_fly.drain(..).count();
            self.answered = now;
            self.xq = lines.iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with(';')).collect();
            (self.x_total, self.x_acked, self.sent, self.x_ok_at) = (self.xq.len(), 0, 0, 0.0);
            self.x_fly.clear();
            self.job = Job::Running;
            self.job_started = now;
            self.job_seconds = 0.0;
            return self.note(&format!("Job started: {} lines", self.x_total));
        }
        let mode = (self.laser_mode_off, self.said_mode_off);
        lines.iter().for_each(|l| self.may_rescale(l)); // (a G-code file may set $30: asked for again after it)
        // laser mode switched by the job itself: the last one before its beam comes on counts for its burns, one at the end
        // only puts it back (were it refused, the job would end there)
        (self.laser_mode_off, self.said_mode_off) = mode;
        let lit = |l: &str| bare(l).split('S').skip(1).any(|s| s.split(|c: char| !c.is_ascii_digit() && c != '.').next().and_then(|v| v.parse::<f64>().ok()).is_some_and(|v| v > 0.0));
        let dark = lines.iter().take_while(|l| !lit(l));
        if let Some(on) = dark.filter(|_| self.is_grbl()).filter_map(|l| grbl::clean_line(l).strip_prefix("$32=")?.parse::<f64>().ok()).last() {
            (self.laser_mode_off, self.said_mode_off) = (on == 0.0, on == 0.0);
        }
        // a frame still going round ends here, its beam off first; its answers on the way aren't the job's
        let mut cut = false;
        if !self.frame_q.is_empty() {
            self.frame_q.clear();
            self.send_line("M5");
            cut = self.is_grbl();
        }
        // (in the order they went out: the M5 just now is the last of them)
        let mut owed: Vec<usize> = self.side.drain(..).map(|s| s.0).collect();
        let at = owed.len() - if cut { 1 } else { 0 };
        owed.splice(at..at, self.frame_fly.drain(..));
        self.streamer.stop(); // nothing of the last job counts for this one
        if !self.marlin {
            owed.iter().for_each(|n| self.streamer.foreign_line(*n));
        }
        self.streamer.load(lines);
        self.z_from = (self.is_grbl() && self.status.valid).then(|| self.status.wpos().z + std::mem::take(&mut self.z_back));
        // a link that waits for the controller's answers itself gets lines ahead, so none waits for the next frame: well
        // ahead for GRBL; a few for one line at a time (Marlin's Pause waits for what was handed over)
        let single = self.marlin || self.sync;
        // the browser: Marlin stays fed from the frames (its Pause has no hold, so lines handed over would still burn)
        let off = cfg!(target_arch = "wasm32") && self.marlin;
        let paced = self.link.as_mut().is_some_and(|l| {
            l.pace(if off { 0 } else if single { 1 } else { grbl::RX_BUFFER - 1 });
            l.paced()
        });
        self.streamer.set_window(match (paced, single) {
            (false, _) => 0,
            (true, true) => 512,
            // the browser: about a second of lines, so a page that hangs can't leave a long job running with no Stop
            (true, false) if cfg!(target_arch = "wasm32") => 1 << 13,
            (true, false) => 1 << 16,
        });
        self.streamer.start();
        (self.switches, self.dark) = (Vec::new(), false);
        (self.held, self.sent, self.side_oks, self.last_on) = (VecDeque::new(), 0, if self.marlin { owed.len() } else { 0 }, String::new());
        self.job = Job::Running;
        self.job_started = now;
        self.job_seconds = 0.0;
        self.note(&format!("Job started: {} lines", self.streamer.total()));
    }
    pub fn pause(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            return g.pause();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            k.pause();
            return self.k40_alert();
        }
        if self.is_m1() {
            self.alert = Some("Pause the M1 with its own button".into());
            return;
        }
        if let Some(r) = &mut self.ruida {
            return r.pause();
        }
        if self.job == Job::Running {
            if self.f1 {
                // nothing to send: the lines stop, the few in its buffer run out and M4 keeps the beam off at rest
            } else if self.xtool {
                self.send_line("M22 S1");
            } else if self.marlin {
                // no feed hold: the lines stop and its buffer runs out; the beam goes off so a pause after a dot's or
                // a pierce's switch-on doesn't burn one spot (M107: a laser on the fan pin)
                self.send_lines(&["M5".into(), "M107".into()]);
                self.side_oks += 2;
            } else {
                self.realtime(grbl::HOLD);
            }
            self.hold_off = false;
            self.streamer.pause();
            self.job = Job::Paused;
            self.note("Paused");
        }
    }
    pub fn resume(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            return g.resume();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            return k.resume();
        }
        if self.is_m1() {
            self.alert = Some("Resume the M1 with its own button".into());
            return;
        }
        if let Some(r) = &mut self.ruida {
            return r.resume();
        }
        if self.job == Job::Paused {
            if self.f1 {
            } else if self.xtool {
                self.send_line("M22 S2");
            } else if self.marlin {
                let on = if self.dark { self.lit().unwrap_or_default() } else { self.last_on.clone() };
                if !on.is_empty() {
                    self.send_line(&on);
                    self.side_oks += 1;
                }
            } else {
                if let Some(on) = self.lit().filter(|_| self.dark) {
                    self.send_line(&on); // ahead of the lines that wait
                    self.side_oks += 1;
                }
                self.realtime(grbl::RESUME);
                self.status.state = "Run".into(); // not the old hold, should Pause come again before the next report
            }
            if let Some(l) = &mut self.link {
                l.hold(false); // the lines held since the computer slept
            }
            self.dark = false;
            self.streamer.start();
            self.job = Job::Running;
            self.note("Resumed");
            if self.hold_off {
                self.alert = Some("Resumed".into()); // the status bar still said "Paused, beam off"
            }
        }
    }
    /// Stop everything: hold, then reset (the beam goes off, the buffer is dropped); the job can't continue.
    pub fn stop(&mut self) {
        self.hand = HandBeam::default();
        self.refused = None; // (a reset empties its buffer)
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            return g.stop();
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            k.stop();
            self.k40_alert();
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &mut self.m1 {
            return m.stop();
        }
        if let Some(r) = &mut self.ruida {
            return r.stop();
        }
        if self.f1 {
            // BeamInk's stop: the beam-off line, then the firmware's own stop on its web port
            (self.held, self.xq, self.x_fly) = (VecDeque::new(), VecDeque::new(), VecDeque::new());
            self.send_line("G0 S0");
            #[cfg(not(target_arch = "wasm32"))]
            f1_http_stop(self.f1_host.clone());
        } else if self.xtool {
            // the S1's cancel (it answers "M108 ok", then M222 S18 → S1); what it had queued may still run out
            self.held.clear();
            self.xq.clear();
            self.send_line("M108");
        } else if self.marlin {
            // quick stop (immediate with Marlin's emergency parser): the planner's moves are dropped, then the beam off
            self.held.clear();
            if let Some(l) = &mut self.link {
                l.drop_queued(true); // lines handed over but not sent
            }
            // M107: a laser on the fan pin goes off too; G90: a job from the current position runs in relative mode
            self.send_lines(&["M410".into(), "M5".into(), "M107".into(), "G90".into()]);
        } else {
            self.realtime(grbl::HOLD);
            self.realtime(grbl::RESET);
            self.side_oks = 0;
        }
        self.streamer.stop();
        self.frame_q.clear();
        self.frame_fly.clear();
        self.side.clear();
        if self.job != Job::None {
            self.job = Job::None;
            self.note("Stopped");
            if std::mem::take(&mut self.hold_off) {
                self.alert = Some("Stopped".into());
            }
        }
    }
    /// a Stop or Pause that didn't get through (`tick` only sees what fails inside it)
    #[cfg(not(target_arch = "wasm32"))]
    fn k40_alert(&mut self) {
        if let Some(e) = self.k40.as_ref().map(|k| k.error.clone()).filter(|e| !e.is_empty()) {
            self.alert = Some(e);
        }
    }
    /// the port went away right after opening: it opens again in 2 s
    #[cfg(test)]
    pub fn test_reopening(&mut self) {
        (self.serial, self.reopen_in) = (Some(("/dev/none".into(), 115_200)), Some(2.0));
    }
    #[cfg(test)]
    pub fn set_job(&mut self, job: Job) {
        self.job = job;
    }
    /// GRBL said $32=0: a feed hold leaves the beam on
    fn beam_stays_on(&self) -> bool {
        self.is_grbl() && self.laser_mode_off
    }
    /// a job is running on a real link that waits for the app to feed it: `Keeper` does, between frames
    fn wants_feeding(&self) -> bool {
        self.job == Job::Running && !self.sim && self.link.as_ref().is_some_and(|l| !l.paced())
    }
    fn between(&mut self, now: f64) {
        if self.wants_feeding() {
            self.tick(now, 0.0); // dt belongs to the frames
        }
    }
    /// The page is about to close or reload and the browser can still ask: true = something is going on, so it must.
    /// The laser waits already while it asks: a job is paused, or stopped where a pause leaves the beam on ($32=0), and
    /// anything else that moves or burns is stopped. The question gives those bytes the time to go out.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn page_leaving(&mut self, now: f64) -> bool {
        if !self.at_work() {
            return false;
        }
        self.interrupted = true; // no further lap of a looping frame by itself
        if self.ruida.as_ref().is_some_and(|r| r.uploading()) {
            return true; // a file on its way into the controller's memory: a Pause or Stop would end what the laser runs meanwhile
        }
        match self.job_state() {
            // (paused a moment ago: until the hold is reported nothing has switched the beam off, and nothing ticks now)
            Job::Running if self.beam_stays_on() => self.stop(),
            Job::Paused if self.beam_stays_on() && !self.hold_off => self.stop(),
            Job::Running => self.pause(),
            Job::Paused => {}
            _ => self.stop(),
        }
        self.tick(now, 0.0);
        let held = self.job_state() == Job::Paused;
        self.alert = Some(if held { "The job is paused: this tab was about to close. Check the laser, then press Resume" } else { "The laser was stopped: this tab was about to close" }.into());
        true
    }
    /// The page is going: the last chance to stop the laser. Best effort: the browser may end the page first, and one that
    /// is killed doesn't call this.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn page_gone(&mut self, now: f64) {
        if self.at_work() && !self.ruida.as_ref().is_some_and(|r| r.uploading()) {
            self.stop();
            self.tick(now, 0.0);
        }
    }
    /// a real laser is in a job, on its way somewhere, or has its beam on (typed in the Console)
    #[cfg(any(target_arch = "wasm32", test))]
    fn at_work(&self) -> bool {
        if self.sim {
            return false;
        }
        // (a Ruida that has its whole job, or runs one from its own panel, needs no tab; its jogs and frames have no beam)
        if let Some(r) = &self.ruida {
            let cut_short = r.phase == Phase::Failed && self.state_text().0 == "Run"; // it burns what it got
            return matches!(r.phase, Phase::Sending | Phase::Paused) || (r.phase == Phase::Running || cut_short) && !r.whole;
        }
        let st = self.state_text().0;
        // "Run" with nothing of ours going on is the end of a job or a frame the laser has whole, its M5 too, or a job from
        // the board's own card: left alone
        self.link.is_some()
            && (matches!(self.job, Job::Running | Job::Paused)
                || !self.frame_q.is_empty()
                || !self.frame_fly.is_empty()
                || matches!(st.as_str(), "Home" | "Jog")
                || self.job == Job::Failed && self.moving() && !self.hand.settled // the cuts of a refused job run on, its M5 behind them
                || (self.unsure.is_some() || self.leaving.is_some() && !self.stop_ok) && self.moving() // the Stop may not have got there
                || self.hand.on
                || self.hand.fan
                || self.is_grbl() && (self.hand.typed && (matches!(st.as_str(), "Run" | "Hold:0" | "Hold:1") || !self.hand.settled) || matches!(st.as_str(), "Idle" | "Alarm") && self.status.valid && self.status.rpm > 0.0))
    }
    /// These lines can leave the beam on over a standing head when they stop coming (the browser tab feeds them): GRBL
    /// switches it off there in M4 with laser mode on ($32=1), not in M3; Marlin and a laser on the fan output don't. What a
    /// Ruida does isn't known, so it counts as one that doesn't.
    pub fn beam_outlives<'a>(&self, mut lines: impl Iterator<Item = &'a str>) -> bool {
        let on = |l: &str| l.contains(['M', 'm']) && m_words(l).iter().any(|m| matches!(m, 3 | 106));
        !self.sim && (self.is_ruida() || self.is_gcode() && (self.marlin || self.beam_stays_on() || self.hand.on || self.hand.fan || lines.any(on)))
    }
    /// The browser tab was hidden: nothing feeds the laser until it is in view again, so the job pauses. The page itself
    /// has already told a USB laser (gcarve-ui webserial); one reached through GBurn Link is told here.
    #[cfg(target_arch = "wasm32")]
    fn page_hidden(&mut self, now: f64) {
        self.interrupted = true;
        if self.job != Job::Running && self.job != Job::Paused && self.frame_q.is_empty() && !self.sim {
            self.jog_cancel(); // "Hold to move": the release is only seen in a frame, and none comes now
        }
        if self.ruida.is_some() && self.sending() {
            self.pause();
            self.tick(now, 0.0); // the Pause goes out
            return self.hidden_alert();
        }
        let running = self.job == Job::Running && !self.sim && self.link.is_some();
        if running && gcarve_ui::webserial::held_on_hide() {
            self.held_by_page();
        } else if self.wants_feeding() {
            self.pause();
            self.hidden_alert();
        } else if !self.frame_q.is_empty() && !self.sim {
            // the rest of the frame, its beam-off line too, would wait here with the beam on at a corner
            self.stop();
            self.alert = Some("Frame stopped: the browser tab was hidden".into());
        } else if self.job == Job::Paused && !self.hold_off && self.beam_stays_on() {
            self.tick(now, 0.0); // until the hold is reported and the beam is off
        }
    }
    #[cfg(target_arch = "wasm32")]
    fn held_by_page(&mut self) {
        if self.marlin {
            self.side_oks += 2;
        }
        self.hold_off = false;
        self.streamer.pause();
        self.job = Job::Paused;
        if gcarve_ui::webserial::slept() {
            self.go_dark();
        }
        self.hidden_alert();
    }
    #[cfg(target_arch = "wasm32")]
    fn hidden_alert(&mut self) {
        self.note("Paused: the browser tab was hidden, or the computer slept");
        self.alert = Some("The job is paused: the browser tab was hidden or the computer slept, and then it can't feed the laser. Check the laser, then press Resume and keep this tab in view".into());
    }
    pub fn progress(&self) -> (usize, usize) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return (g.sent, g.total);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return (k.sent, k.total);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return ((m.phase == Phase::Done) as usize, 1);
        }
        if let Some(r) = &self.ruida {
            return (r.acked, r.total);
        }
        if self.xtool {
            return (self.x_acked, self.x_total);
        }
        (self.streamer.acked(), self.streamer.total())
    }
    pub fn job_error(&self) -> &str {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return &g.error;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return &k.error;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return &m.error;
        }
        if let Some(r) = &self.ruida {
            return &r.error;
        }
        self.streamer.error()
    }
    pub fn job_time(&self) -> f64 {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            return g.job_seconds;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            return k.job_seconds;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &self.m1 {
            return m.job_seconds;
        }
        if let Some(r) = &self.ruida {
            return r.job_seconds;
        }
        self.job_seconds
    }

    /// machine position, mm
    /// the machine has said where its head is
    pub fn pos_known(&self) -> bool {
        self.ruida.as_ref().map_or(self.state_text().1, |r| r.pos_known())
    }
    pub fn pos_mm(&self) -> (f64, f64) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &self.galvo {
            let p = g.pos_mm(self.bed);
            return (p.x, p.y);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &self.k40 {
            let p = k.pos_mm();
            return (p.x, p.y);
        }
        if let Some(r) = &self.ruida {
            let p = r.pos_mm();
            return (p.x, p.y);
        }
        // reports are in mm, the simulator's too (gcarve's GrblSim reports like a real controller)
        let k = 1.0;
        let p = self.status.wpos();
        let p = if self.swap { gcarve_core::gcode::Vec3 { x: p.y, y: p.x, z: p.z } } else { p };
        (self.mirror[0].map_or(p.x * k, |w| w - p.x * k), self.mirror[1].map_or(p.y * k, |h| h - p.y * k))
    }

    /// Every frame: move the simulator's clock, read what came in, answer it, feed the streamer, poll the status.
    pub fn tick(&mut self, now: f64, dt: f64) {
        #[cfg(not(target_arch = "wasm32"))]
        if dt > 0.0 {
            // from the window's thread only (`between` has another): on Windows each thread keeps its own request
            keep_awake(matches!(self.job_state(), Job::Running | Job::Paused));
        }
        self.now = now;
        self.wake();
        self.open_for += dt;
        // the port opened, and that is all: the wrong port or speed said "Connected" and then nothing worked
        if self.unheard() && !self.told_silent && self.open_for > 6.0 && self.leaving.is_none() && !matches!(self.job, Job::Running | Job::Paused) {
            self.told_silent = true;
            self.alert = Some(UNHEARD.into());
        }
        self.unsure = self.unsure.map(|t| t + dt).filter(|t| *t < 20.0);
        if let Some(t) = &mut self.leaving {
            // (what it said meanwhile is read further down: a frame that took seconds, a tab behind others, counts as a short
            // one, or the Stop was "not confirmed" with the answer waiting)
            let late = *t > if self.stay { STAY } else { LEAVE };
            *t += dt.min(0.25);
            self.stop_ok |= self.ruida.as_ref().is_some_and(|r| r.replies >= 2);
            if self.stay && (self.stop_ok || late) {
                self.leaving = None;
                if !std::mem::replace(&mut self.stop_ok, true) {
                    self.note("No sign from the laser that the Stop arrived");
                    self.alert = Some(STOP_UNSURE.into());
                    self.unsure = Some(0.0);
                }
            } else if self.stop_ok || late {
                let ok = self.stop_ok;
                self.disconnect();
                if ok {
                    self.alert = Some("Stopped and disconnected".into());
                }
                return;
            }
        }
        #[cfg(target_arch = "wasm32")]
        if self.web_opening {
            use gcarve_ui::webserial::State;
            match gcarve_ui::webserial::state() {
                State::Open(desc) => {
                    self.web_opening = false;
                    match self.web_ruida.take() {
                        Some(opts) => match Ruida::with_link(Box::new(crate::ruida_link::WebSerialStream::new()), &format!("{desc} (Web Serial)"), opts) {
                            Ok(r) => {
                                self.ruida = Some(r);
                                self.alert = Some(format!("Talking to the Ruida on {desc}…"));
                            }
                            Err(e) => {
                                self.note(&e);
                                self.alert = Some(e);
                            }
                        },
                        None => {
                            self.alert = Some(format!("Connected to {desc}"));
                            self.attach(Box::new(WebSerial { desc, cap: 0 }), false);
                            self.web_age = 0.0;
                            self.web_usb = true;
                        }
                    }
                }
                State::Cancelled => {
                    self.web_opening = false;
                    self.note("No port picked");
                    // ticket #348: someone whose laser never shows in the list needs to know why
                    self.alert = Some(format!("No port picked. {PORT_LIST_HINT}"));
                }
                State::Failed(e) => {
                    self.web_opening = false;
                    gcarve_ui::webserial::close(); // or its failure ends the next connection too, whatever that is
                    self.note(&format!("Couldn't open the port: {e}"));
                    // Linux: the usual cause is permissions or brltty holding a CH340 board, not another tab (ticket #335)
                    let linux = web_sys::window().and_then(|w| w.navigator().user_agent().ok()).is_some_and(|ua| ua.contains("Linux") && !ua.contains("Android") && !ua.contains("CrOS"));
                    // our own page still has it (the browser never finished closing it)
                    let why = if e.contains("already open") { "This page still has it: save your work, then reload the page" } else if linux { LINUX_SERIAL_HINT } else { OPEN_FAILED_HINT };
                    self.alert = Some(format!("Couldn't open the port: {}. {why}", e.trim_end_matches('.')));
                }
                State::Opening => {}
            }
        }
        // a hidden tab gets no frames, so the job runs out of lines, in constant power (M3) with the beam on: the page pauses
        // it the moment it hides (gcarve-ui webserial), and it stays paused until Resume
        #[cfg(target_arch = "wasm32")]
        if self.link.is_some() {
            let bytes: &'static [u8] = match (self.job, self.marlin, self.xtool) {
                (Job::Running, true, _) => b"M5\nM107\n",
                (Job::Running, _, true) => b"M22 S1\n",
                (Job::Running, ..) => b"!",
                _ => b"",
            };
            if gcarve_ui::webserial::held_on_hide() && self.job == Job::Running {
                self.held_by_page();
            } else if self.hide_bytes != bytes {
                self.hide_bytes = bytes;
                gcarve_ui::webserial::on_hide(bytes);
            }
        }
        #[cfg(target_arch = "wasm32")]
        if self.link.is_some() && self.web_usb {
            self.web_age += dt;
            if let gcarve_ui::webserial::State::Failed(e) = gcarve_ui::webserial::state() {
                // lost before the board said anything: it restarted as its port opened; open it again once, no chooser
                if self.leaving.is_none() && self.web_age < 6.0 && !self.status.valid && !self.web_retried && gcarve_ui::webserial::reopen() {
                    self.note(&format!("The port went away right after opening ({e}): the board probably restarted; opening it again"));
                    self.alert = Some("The laser's board restarted when its port opened: connecting again…".into());
                    self.link = None;
                    self.status = MachineStatus::default();
                    self.web_retried = true;
                    self.web_opening = true;
                    return;
                }
                // say which kind of loss it was: the advice differs, and a problem report can then be told apart
                let why = if self.web_retried && !self.status.valid {
                    " It went away again after reopening: the board keeps restarting. Try another cable or USB socket, or the desktop app"
                } else if !self.status.valid {
                    " The laser never answered: check it is switched on, that this is its port, and the baud rate in Machine Settings"
                } else if matches!(self.job, Job::Running | Job::Paused) {
                    &RESUME_HINT[1..] // the format below adds the full stop (was "lost.. The job")
                } else {
                    " It had been connected and idle: was it switched off or unplugged? Connect again"
                };
                // the time connected goes into the text so the error log tells a restart from an unplug
                self.note(&format!("Lost the port after {:.0} s: {e}", self.web_age));
                self.alert = Some(format!("Lost the port after {:.0} s: {}.{why}", self.web_age, e.trim_end_matches('.')));
                self.disconnect();
                return;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(g) = &mut self.galvo {
            self.job_started = now; // frames started from here use the app clock
            let was = g.phase;
            g.tick(now);
            // the set-up's end and a failure reach the status bar (the owner saw Idle in the panel only)
            if was == GPhase::Init && g.phase == GPhase::Idle {
                self.alert = Some("Galvo ready".into());
            } else if std::mem::take(&mut g.untold) {
                // (also when Start or Pause itself failed, between two ticks)
                self.alert = Some(format!("Galvo failed: {}", g.error));
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(k) = &mut self.k40 {
            let was = k.error.clone();
            k.tick(now);
            if !k.error.is_empty() && k.error != was {
                self.alert = Some(k.error.clone());
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(m) = &mut self.m1 {
            let (was, waiting) = (m.error.clone(), m.state_text().starts_with("Press"));
            m.tick(now);
            if m.dead {
                // the first status answer never came, or wasn't an M1's: no link
                self.alert =
                    Some(format!("{}. Newer M1 firmware (40.18 and later) doesn't take jobs this way; over USB its address is usually 201.234.3.1 (Machine Settings › GRBL network address)", m.error));
                self.m1 = None;
                return;
            }
            if !m.error.is_empty() && m.error != was {
                self.alert = Some(m.error.clone());
            } else if !waiting && m.state_text().starts_with("Press") {
                self.alert = Some("The job is on the M1: press its button when it lights blue".into());
            }
            return;
        }
        if let Some(r) = &mut self.ruida {
            // a failure reaches the status bar (it only went to the Laser tab's log)
            let was = r.error.clone();
            r.tick(now);
            if !r.error.is_empty() && r.error != was {
                self.alert = Some(r.error.clone());
            }
            // a browser port that is gone stays gone, also when plugged in again: a job for it waited for ever
            #[cfg(target_arch = "wasm32")]
            if r.lost {
                self.disconnect();
            }
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(t) = self.reopen_in.as_mut() {
            *t -= dt;
            if *t <= 0.0 {
                self.reopen_in = None;
                if let Some((path, baud)) = self.serial.clone() {
                    match self.connect_serial(&path, baud) {
                        Ok(()) => self.link_age = 10.0, // only one try: a second loss is reported
                        Err(e) => self.alert = Some(format!("Couldn't open {path} again after the board restarted: {e}")),
                    }
                }
            }
            return;
        }
        let Some(link) = &mut self.link else { return };
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.link_age += dt;
        }
        if let Some(e) = link.error() {
            #[cfg(not(target_arch = "wasm32"))]
            if self.leaving.is_none() && self.serial.is_some() && self.link_age < 6.0 && !self.status.valid && !matches!(self.job, Job::Running | Job::Paused) {
                self.note(&format!("The port went away right after opening ({e}): the board probably restarted; opening it again"));
                self.alert = Some("The laser's board restarted when its port opened: connecting again…".into());
                let keep = self.serial.clone();
                self.disconnect();
                self.serial = keep;
                self.reopen_in = Some(2.0);
                return;
            }
            self.note(&format!("Lost the laser: {e}"));
            // mid-job: Preview's slider sits where the lines stopped, so Start here picks it up after a reconnect
            let resume = if matches!(self.job, Job::Running | Job::Paused) {
                RESUME_HINT
            } else {
                ""
            };
            // Windows powers idle USB ports down (USB selective suspend), which drops GRBL jobs part way
            let win = if cfg!(windows) {
                " If this keeps happening on Windows: Control Panel › Power Options › Change plan settings › Advanced › USB settings › USB selective suspend: Disabled, and use a short cable straight into the computer."
            } else {
                ""
            };
            // one full stop between the parts, whatever the system's text ends with (it read "Accesso negato.. The job…")
            self.alert = Some(format!("Lost the laser: {}{resume}.{win}", e.trim_end_matches('.')));
            self.disconnect();
            return;
        }
        let Some(link) = &mut self.link else { return };
        link.tick(dt);
        let bytes = link.recv();
        // GRBL answers `?` five times a second, whatever it does: silence in a job is a dead laser, cable or Wi-Fi
        // (the xTool S1 and Marlin say nothing during one long cut, the F1 has its own rule)
        if !bytes.is_empty() || self.job != Job::Running || self.sim || self.f1 {
            self.heard = now;
        } else if !self.is_grbl() && now - self.heard > SILENT_LONG {
            self.heard = f64::MAX; // said once
            self.note("No answer from the laser");
            self.alert = Some("The laser hasn't said anything for a minute. In one very long cut that is normal; otherwise go and look at it now: is it on, is the cable fine? Stop ends the job here".into());
        } else if self.is_grbl() && now - self.heard > SILENT {
            self.heard = f64::MAX; // said once
            self.note("No answer from the laser");
            self.alert = Some("The laser hasn't answered for 5 s and the job may have stopped anywhere. Go and look at it now: is it on, is the cable or Wi-Fi fine? Stop ends the job here".into());
        }
        if !bytes.is_empty() {
            self.rx.push_str(&String::from_utf8_lossy(&bytes));
            while let Some(i) = self.rx.find('\n') {
                let line = self.rx[..i].trim_end_matches('\r').trim().to_string();
                self.rx.drain(..=i);
                self.on_line(&line);
            }
        }
        // the xTools: no answer to a line for this long, and none is coming (GRBL: see its status report)
        if self.marlin && now - self.answered > 10.0 && self.side.back().is_some_and(|s| now - s.1 > 10.0) {
            self.side.clear();
            if let Some(l) = &mut self.link {
                l.drop_queued(true); // nor does the link wait for it
            }
        }
        if self.xtool && now - self.answered > 10.0 {
            self.side_oks = 0;
            if self.side.back().is_none_or(|s| now - s.1 > 10.0) {
                self.side.clear();
                self.frame_fly.clear();
            }
        }
        // a line refused just before Pause: the lines behind it are gone from the link, so there is nothing to resume
        if self.job == Job::Paused && !self.xtool && !self.streamer.running() && !self.streamer.error().is_empty() {
            let e = self.streamer.error().to_string();
            self.stop();
            self.job = Job::Failed;
            self.note(&format!("Job stopped: {e}"));
            self.alert = Some(format!("Job stopped, the laser refused a line: {e}"));
        }
        // (half a second later: GRBL hears nothing while it writes a setting to its memory)
        let still = !matches!(self.job, Job::Running | Job::Paused) && self.frame_q.is_empty() && self.frame_fly.is_empty() && self.status.state.starts_with("Idle");
        if still && self.rescale.is_some_and(|t| now - t > 0.5) {
            (self.rescale, self.listed, self.asked) = (Some(now + 1.5), false, true); // no answer: again in 2 s
            self.send_line("$$");
        }
        // With $32 = 0 (CNC mode) GRBL holds still with the beam ON: a burnt spot, or a fire. Its spindle stop byte switches
        // it off, only during a hold; the same byte again switches it on, so once a pause, and only when the controller itself
        // said $32=0. Resume restores the beam (grbl protocol.c, SPINDLE_STOP_OVR). In laser mode GRBL does this itself.
        if self.job == Job::Paused && !self.hold_off && self.is_grbl() && self.said_mode_off && self.status.state == "Hold:0" {
            self.hold_off = true;
            self.realtime(0x9e);
            self.note("Beam off while paused ($32=0)");
            self.alert = Some("Paused, beam off. Laser mode is off on the controller ($32=0), so Resume can leave a mark: for the next job set $32 to 1 (Laser › Controller › GRBL Settings)".into());
        }
        if self.job == Job::Paused && self.xtool {
            self.x_ok_at = now - self.job_started; // a pause isn't a silence: the 5 s wait starts again at Resume
        }
        if self.job == Job::Running && self.xtool {
            // the first lines are answered at once; later ones wait for room behind cuts that can take a while
            let patience = if self.x_acked < 8 { 5.0 } else { 60.0 };
            self.job_seconds = now - self.job_started;
            if self.side_oks > 0 {
                self.x_ok_at = self.job_seconds; // none of its lines is out yet: the wait begins with the first
            }
            // the S1: one line at a time, the next after its ok; the F1: GRBL's 127-character count
            let room = if self.f1 { 127 } else { 0 };
            while let Some(line) = self.xq.front().filter(|_| self.side_oks == 0) {
                if !self.x_fly.is_empty() && self.x_fly.iter().sum::<usize>() + line.len() + 1 > room {
                    break;
                }
                let line = self.xq.pop_front().unwrap_or_default();
                if let Some(l) = &mut self.link {
                    l.send(format!("{line}\n").as_bytes());
                }
                self.x_fly.push_back(line.len() + 1);
                self.sent += 1;
            }
            if self.xq.is_empty() && self.x_acked >= self.x_total {
                self.job = Job::Done;
                self.note(&format!("Job done in {:.0} s", self.job_seconds));
            } else if self.f1 && !self.x_fly.is_empty() && self.job_seconds - self.x_ok_at > patience {
                self.stop(); // beam off, and the firmware's own stop
                self.job = Job::Failed;
                self.alert = Some(format!("The xTool F1 stopped answering (no ok in {patience:.0} s): job stopped. Is it on firmware before 40.51?"));
                self.note("Job stopped: no answer");
            }
        } else if self.job == Job::Running {
            self.job_seconds = now - self.job_started;
            if self.streamer.tool_wait().is_some() {
                self.streamer.next_tool(); // M6 in a file: a laser has no tools to change (the job waited here for ever)
            }
            let fed = self.link.as_ref().is_some_and(|l| l.paced()); // the link waits for each answer itself
            let chunk = self.streamer.next_chunk();
            self.held.extend(chunk.lines().map(|l| format!("{l}\n")));
            // buffered: everything the streamer allows; synchronous: one line, only when the last one was answered
            while let Some(line) = self.held.front() {
                if self.sync && !fed && self.sent > self.streamer.acked() {
                    break;
                }
                if let Some(l) = &mut self.link {
                    l.send(line.as_bytes());
                }
                // the M code's number alone (M410 isn't M4; the streamer drops spaces: "M4IS0")
                let m: String = line.strip_prefix('M').map_or(String::new(), |r| r.chars().take_while(char::is_ascii_digit).collect());
                if matches!(m.as_str(), "3" | "4" | "5" | "106" | "107") {
                    self.switches.push((self.sent, line.trim_end().to_string()));
                }
                match m.as_str() {
                    "3" | "4" | "106" => self.last_on = line.trim_end().to_string(),
                    "5" | "107" => self.last_on.clear(),
                    _ => {}
                }
                self.held.pop_front();
                self.sent += 1;
                if self.sync && !fed {
                    break;
                }
            }
            if self.streamer.done() {
                self.job = Job::Done;
                self.z_from = None;
                self.note(&format!("Job done in {:.0} s", self.job_seconds));
            } else if !self.streamer.running() && !self.streamer.error().is_empty() {
                let e = self.streamer.error().to_string();
                // the lines already handed to the link must not run on, and the beam goes off
                self.held.clear();
                if let Some(l) = &mut self.link {
                    l.drop_queued(false);
                }
                self.send_line("M5");
                if self.marlin {
                    self.send_line("M107");
                }
                self.refused = self.is_grbl().then_some(now);
                self.job = Job::Failed;
                self.note(&format!("Job stopped: {e}"));
            }
        } else if self.job != Job::Paused {
            self.feed_frame();
        }
        if self.f1 {
            // nothing to poll on 8780
        } else if self.xtool {
            // (its answer ends in an ok as well: only while no line waits for one)
            if self.job != Job::Running && self.job != Job::Paused && self.side.is_empty() && self.frame_fly.is_empty() && now - self.last_poll > 0.5 {
                self.last_poll = now;
                if let Some(l) = &mut self.link {
                    l.send(b"?\n");
                }
            }
        } else if self.marlin {
            // M114 goes through Marlin's queue (and its ok would count for the job): only between jobs
            // (one at a time: while Home runs they only piled up in its buffer)
            if self.job != Job::Running && self.job != Job::Paused && self.frame_fly.is_empty() && self.side.is_empty() && now - self.last_poll > 0.5 {
                self.last_poll = now;
                if let Some(l) = &mut self.link {
                    l.send(b"M114\n");
                    self.side.push_back((5, now)); // its ok isn't the next job's
                }
            }
        } else if now - self.last_poll > 0.2 {
            self.last_poll = now;
            self.realtime(grbl::STATUS);
        }
    }

    fn on_line(&mut self, line: &str) {
        if line.is_empty() {
            return;
        }
        let line = if is_ok(line) { "ok" } else { line };
        if grbl::parse_status(line, &mut self.status, self.unit) {
            // it stands idle and still hasn't answered a line of ours: that one got lost
            if self.status.state.starts_with("Idle") && self.side.back().is_some_and(|s| self.now - s.1 > 2.0) {
                self.side.clear();
                if let Some(l) = self.link.as_mut().filter(|_| self.frame_fly.is_empty()) {
                    l.drop_queued(true); // nor does the link wait for it
                }
            }
            // (half a second of standing still: the last lines are read out of its buffer by then)
            if let Some(t) = self.refused {
                if !self.status.state.starts_with("Idle") {
                    self.refused = Some(self.now);
                } else if self.now - t > 0.5 {
                    self.refused = None;
                }
            }
            self.hand.report(!matches!(self.job, Job::Running | Job::Paused) && self.status.state == "Idle" && line.contains("FS:") && self.status.rpm == 0.0);
            // a busy laser that says Idle or Alarm after the Stop got it (some boards print no banner)
            self.stop_ok |= self.leaving.is_some_and(|t| t > 0.3) && ["Idle", "Alarm", "Sleep"].iter().any(|s| self.status.state.starts_with(s));
            if self.leaving.is_none() && ["Idle", "Alarm", "Sleep"].iter().any(|s| self.status.state.starts_with(s)) {
                self.late_stop();
            }
            return; // status reports are not logged (5 a second)
        }
        let framing = !self.frame_q.is_empty() || !self.frame_fly.is_empty();
        if line == "ok" || line.starts_with("error") {
            self.answered = self.now;
            if !matches!(self.job, Job::Running | Job::Paused) && self.side.pop_front().is_none() {
                self.frame_fly.pop_front();
            }
        }
        if line.starts_with("error") {
            if let Some(l) = &mut self.link {
                l.drop_queued(false); // seen: the link's thread may send again
            }
        }
        // the board restarted by itself (E-stop, a dip in the supply) or stopped with an alarm: the job is over, nothing
        // more of it goes out, and no answer comes for what waited
        let restarted = line.starts_with("Grbl");
        if restarted || line.starts_with("ALARM") && !matches!(line, "ALARM:4" | "ALARM:5") {
            self.hand = HandBeam::default();
        }
        if restarted && self.leaving.is_none() {
            self.late_stop();
        }
        self.stop_ok |= restarted || (self.xtool && !self.f1 && line.starts_with("M108")); // each after the Stop only
        if self.is_grbl() && (restarted || line.starts_with("ALARM")) {
            self.refused = None;
            if let Some(l) = &mut self.link {
                l.drop_queued(true);
            }
            self.frame_q.clear();
            self.frame_fly.clear();
            self.side.clear();
            if matches!(self.job, Job::Running | Job::Paused) {
                self.z_from = None;
                self.held.clear();
                self.streamer.stop();
                self.job = Job::Failed;
                self.alert = Some(if restarted {
                    "Job stopped: the laser restarted by itself (E-stop, reset button or a dip in its power). Home it, or check where the head is, before the next Start".into()
                } else {
                    let n = line.strip_prefix("ALARM:").and_then(|n| n.trim().parse().ok()).unwrap_or(0);
                    format!("Job stopped by the laser ({line} {}). Press Stop to reset it, then Home or Unlock", grbl::alarm_text(n))
                });
                self.note("Job stopped");
            }
        }
        // a board that restarted as its port opened never saw the first $$ (its $30 is the power scale): ask again
        if line.starts_with("Grbl") && self.is_grbl() && self.settings.is_empty() && !matches!(self.job, Job::Running | Job::Paused) {
            self.send_line("$$");
        }
        if self.xtool {
            if let Some(v) = line.strip_prefix("MPos:") {
                let n: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if n.len() >= 2 {
                    (self.status.mpos.x, self.status.mpos.y) = (n[0], n[1]);
                    self.status.valid = true;
                    if !matches!(self.job, Job::Running | Job::Paused) {
                        self.status.state = "Idle".into();
                    }
                }
                return;
            }
            if (line == "ok" || line.starts_with("error")) && self.side_oks > 0 && matches!(self.job, Job::Running | Job::Paused) {
                self.side_oks -= 1; // a frame's, a jog's or Home's
                return self.note(line);
            }
            if line == "ok" {
                if matches!(self.job, Job::Running | Job::Paused) && self.x_acked < self.sent {
                    self.x_acked += 1;
                    self.x_fly.pop_front();
                    self.x_ok_at = self.job_seconds;
                }
                return; // a job line's ok, or the poll's own
            }
            if line.starts_with("error") && matches!(self.job, Job::Running | Job::Paused) && self.x_acked < self.sent {
                self.x_acked += 1;
                self.x_fly.pop_front();
                self.x_ok_at = self.job_seconds; // answered all the same: note it and go on, like GRBL's streamer
                self.alert = Some(format!("xTool: {line}"));
                return self.note(line);
            }
            if let Some(n) = line.strip_prefix("M222 S").and_then(|v| v.trim().parse::<u32>().ok()) {
                self.status.state = xtool_state(n).into();
                if n == 7 || n == 9 {
                    self.alert = Some(format!("xTool: {}", xtool_state(n)));
                }
                return;
            }
            if line.starts_with("M53") {
                if line.contains("B1") {
                    self.alert = Some("xTool: the lid is open (close it to jog, frame or burn)".into());
                } else if line.contains("F1") {
                    self.alert = Some("xTool: FLAME ALARM".into());
                }
                return self.note(line);
            }
            if line.starts_with("ALARM:cancel") {
                self.alert = Some("The xTool canceled the job: is the lid shut and the base / riser switch in place?".into());
                if matches!(self.job, Job::Running | Job::Paused) {
                    self.xq.clear();
                    self.job = Job::Failed;
                }
                return self.note(line);
            }
            if line.starts_with('M') || line.starts_with('[') || line.starts_with("xTool") {
                return self.note(line); // the machine's own messages are not acks
            }
        }
        if self.marlin && line == "start" && !matches!(self.job, Job::Running | Job::Paused) {
            // restarted (many boards do as their port opens): no answer comes for what waited
            self.side.clear();
            self.frame_q.clear();
            self.frame_fly.clear();
            if let Some(l) = &mut self.link {
                l.drop_queued(true);
            }
        }
        if self.marlin && matches!(self.job, Job::Running | Job::Paused) && (line.starts_with("Error:") || line == "start") {
            // halted by itself, or restarted: no ok comes any more, and the job waited for one
            self.held.clear();
            self.streamer.stop();
            if let Some(l) = &mut self.link {
                l.drop_queued(true);
            }
            self.send_lines(&["M5".into(), "M107".into()]);
            self.job = Job::Failed;
            self.alert = Some(if line == "start" {
                "Job stopped: the laser restarted by itself (reset button or a dip in its power). Home it, or check where the head is, before the next Start".into()
            } else {
                format!("Job stopped by the laser: {}", line[6..].trim())
            });
            return self.note(line);
        }
        if self.marlin {
            // M114: "X:10.00 Y:20.00 Z:0.00 E:0.00 Count X:…": the position (mm), no state word
            if let Some(p) = marlin_pos(line) {
                self.stop_ok |= self.leaving.is_some_and(|t| t > 0.3); // asked for after the Stop: never during a job
                (self.status.mpos.x, self.status.mpos.y) = p;
                self.status.valid = true;
                self.status.state = if self.job == Job::Running { "Run".into() } else { "Idle".into() };
                return;
            }
            if line == "ok" && self.side_oks > 0 {
                self.side_oks -= 1; // a pause / resume line's own ok
                return;
            }
            if line == "ok" && !matches!(self.job, Job::Running | Job::Paused) {
                return; // the poll's own ok (a job line answered during a pause still counts for the job)
            }
            if line.starts_with("echo:busy") {
                self.answered = self.now; // (Home takes its time)
                return;
            }
        }
        // a list without $32 (GRBL 0.9): no laser mode, the beam stays on in a hold and over a standing head
        self.laser_mode_off |= line == "ok" && self.is_grbl() && !self.settings.is_empty() && !self.settings.iter().any(|(k, _)| *k == 32);
        if line == "ok" && self.listed && !matches!(self.job, Job::Running | Job::Paused) {
            (self.rescale, self.listed) = (None, false);
        }
        if let Some((k, v)) = grbl::parse_setting(line) {
            self.lists = true;
            self.listed = self.rescale.is_some() && self.asked;
            if k == 30 {
                self.s_max = v;
                self.rescale = self.rescale.filter(|_| !self.asked);
            }
            // $32 = 0 (CNC mode) waits at every corner with the beam on: dark dots at corners and starts
            if k == 32 && v == 0.0 && !self.marlin {
                self.alert = Some("Laser mode is off on the controller ($32=0): corners and starts will burn dark dots. Laser › Controller › GRBL Settings: set $32 to 1".into());
            }
            if k == 32 {
                (self.laser_mode_off, self.said_mode_off) = (v == 0.0, v == 0.0 && (self.said_mode_off || self.rescale.is_none() || self.asked)); // (0 again, from an older list: no change)
            }
            match self.settings.iter_mut().find(|(n, _)| *n == k) {
                Some(s) => s.1 = v,
                None => self.settings.push((k, v)),
            }
            if k == 13 {
                // the last position was read in the other unit (the work offset comes only now and then)
                let f = if v == 1.0 { MM_PER_IN } else { 1.0 } / std::mem::replace(&mut self.unit, if v == 1.0 { MM_PER_IN } else { 1.0 });
                for p in [&mut self.status.mpos, &mut self.status.wco] {
                    (p.x, p.y, p.z) = (p.x * f, p.y * f, p.z * f);
                }
            }
            return;
        }
        if line == "ok" && self.side_oks > 0 && self.is_grbl() {
            self.side_oks -= 1; // the beam-off's or -on's own (`go_dark`)
            return;
        }
        let ours = self.streamer.acked();
        if !self.streamer.on_response(line) || line.starts_with("error") {
            let text = if let Some(n) = line.strip_prefix("error:") {
                format!("{line} {}", grbl::error_text(n.trim().parse().unwrap_or(0)))
            } else if let Some(n) = line.strip_prefix("ALARM:") {
                format!("{line} {}", grbl::alarm_text(n.trim().parse().unwrap_or(0)))
            } else {
                line.to_string()
            };
            self.note(&text);
            // a line sent before Start was refused: the link threw the job's first lines away with it
            if line.starts_with("error") && (self.job == Job::Running && self.streamer.running() || self.job == Job::Paused) && self.streamer.acked() == ours {
                self.stop();
                self.job = Job::Failed;
                self.alert = Some(format!("Job stopped: the laser refused a line sent just before Start ({text}). Press Start again"));
            }
            // a line was refused during a frame, and the rest of the frame went with it, its beam-off line too (that one may
            // have been with the link already: `frame_q` is empty then)
            if line.starts_with("error") && self.is_grbl() && framing && !matches!(self.job, Job::Running | Job::Paused) {
                self.stop();
                self.interrupted = true;
                self.alert = Some(format!("Frame stopped: the laser refused a line ({text})"));
            }
        }
    }
}

// What a crash of the web app still sends (no memory is freed then, so `Drop` below never runs): the bytes that stop the
// laser in use, empty while it does nothing. Kept up to date by every `tick`, as nothing can be worked out any more then.
#[cfg(target_arch = "wasm32")]
thread_local!(static CRASH_STOP: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(Vec::new()) });
/// the panic hook: true = a laser was at work and was told to stop
#[cfg(target_arch = "wasm32")]
pub fn stop_on_crash() -> bool {
    let out = CRASH_STOP.with(|c| c.try_borrow_mut().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default());
    if !out.is_empty() {
        gcarve_ui::webserial::drop_queued(true); // lines handed over but not sent
    }
    for b in &out {
        gcarve_ui::webserial::write(b); // (no port: nothing happens)
        crate::ruida_link::send_on_crash(b);
    }
    !out.is_empty()
}
impl Laser {
    /// the bytes that stop this laser now, whatever state the app is in; empty = it does nothing that needs it
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn crash_stop(&self) -> Vec<Vec<u8>> {
        if !self.at_work() || self.ruida.as_ref().is_some_and(|r| r.uploading()) {
            return Vec::new();
        }
        if let Some(r) = &self.ruida {
            return vec![r.stop_bytes(); 3];
        }
        vec![if self.f1 {
            b"G0 S0\n".to_vec()
        } else if self.xtool {
            b"M108\n".to_vec()
        } else if self.marlin {
            b"M410\nM5\nM107\nG90\n".to_vec()
        } else {
            vec![grbl::HOLD, grbl::RESET]
        }]
    }
}

/// GBurn goes without a word (a crash while drawing): the laser still gets its Stop
impl Drop for Laser {
    fn drop(&mut self) {
        if self.connected() {
            self.disconnect();
        }
    }
}

impl Laser {
    /// BeamInk's session round a few lines (jog, home, frame): `$L`, the source, … `M6 P1`, `$P`
    fn f1_session(&self, body: Vec<String>) -> Vec<String> {
        let src = if self.f1_ir { "M114 S2" } else { "M114 S1" };
        let mut v: Vec<String> = ["$L", "G0 F180000", "M4 S0", "G1 F180000", src, "G21", "G90"].map(String::from).to_vec();
        v.extend(body);
        v.extend(["G90", "G0 S0", "G0 F180000", "G1 F180000", "M6 P1", "$P"].map(String::from));
        v
    }
}

/// The F1's own stop on its web port (POST, then GET: BeamInk tries both); off the UI thread, the result logged nowhere
/// ponytail: fire and forget; the `G0 S0` already went down the job's socket
#[cfg(not(target_arch = "wasm32"))]
fn f1_http_stop(host: String) {
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for method in ["POST", "GET"] {
            let Ok(mut c) = std::net::TcpStream::connect((host.as_str(), 8080)) else { return };
            let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(3)));
            let len = if method == "POST" { "Content-Length: 0\r\n" } else { "" };
            if c.write_all(format!("{method} /processing/stop HTTP/1.1\r\nHost: {host}\r\n{len}Connection: close\r\n\r\n").as_bytes()).is_err() {
                continue;
            }
            let mut head = [0u8; 12];
            if c.read(&mut head).is_ok_and(|n| n >= 12 && head[9] == b'2') {
                return; // "HTTP/1.1 2xx"
            }
        }
    });
}

/// An S1's M222 state number in words (ha-xtool's table)
fn xtool_state(n: u32) -> &'static str {
    match n {
        1 | 3 => "Idle",
        7 => "Lid opened mid-job",
        9 => "Fire alarm",
        10 => "Measuring",
        11 | 12 => "Framing",
        13 | 14 => "Run",
        15 => "Hold",
        18 => "Cancelling",
        19 => "Done",
        22 => "Homing error",
        24 => "Press the machine's button",
        _ => "Busy",
    }
}

/// Marlin's M114 answer → (x, y) mm
fn marlin_pos(line: &str) -> Option<(f64, f64)> {
    let head = line.split(" Count").next()?;
    let get = |k: &str| head.split_whitespace().find_map(|w| w.strip_prefix(k)?.parse::<f64>().ok());
    Some((get("X:")?, get("Y:")?))
}

#[cfg(test)]
mod tests {
    /// a port that takes `room` bytes a call, then says it timed out / took nothing, until given more room
    struct Busy {
        got: Vec<u8>,
        room: usize,
        kind: Option<std::io::ErrorKind>,
    }
    impl std::io::Write for Busy {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            if self.room == 0 {
                return self.kind.map_or(Ok(0), |k| Err(k.into()));
            }
            let k = b.len().min(self.room);
            self.room -= k;
            self.got.extend_from_slice(&b[..k]);
            Ok(k)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_port_lost_right_after_opening_is_opened_again_once() {
        /// a board that drops off USB as soon as it is opened
        struct Gone;
        impl Link for Gone {
            fn send(&mut self, _: &[u8]) {}
            fn recv(&mut self) -> Vec<u8> {
                Vec::new()
            }
            fn error(&mut self) -> Option<String> {
                Some("Access denied".into())
            }
            fn name(&self) -> String {
                "COM4".into()
            }
        }
        let mut l = Laser::default();
        l.attach(Box::new(Gone), false);
        l.serial = Some(("/dev/no-such-port".into(), 115200));
        l.tick(0.0, 0.1);
        assert!(!l.connected() && l.opening() && l.alert.as_deref().unwrap_or("").contains("restarted"), "{:?}", l.alert);
        l.tick(1.0, 2.5); // the reopen: this port can't open, so it says so and stops trying
        assert!(!l.opening() && l.alert.as_deref().unwrap_or("").starts_with("Couldn't open /dev/no-such-port again"), "{:?}", l.alert);
        // a link lost later, or after the board has answered, is reported as lost
        l.attach(Box::new(Gone), false);
        l.serial = Some(("/dev/no-such-port".into(), 115200));
        l.link_age = 7.0;
        l.tick(2.0, 0.1);
        let lost = l.alert.clone().unwrap_or_default();
        assert!(!l.opening() && lost.starts_with("Lost the laser: Access denied.") && !lost.contains(".."), "{lost}");
    }

    #[test]
    fn a_busy_port_keeps_the_bytes_and_only_a_real_error_loses_the_link() {
        for kind in [None, Some(std::io::ErrorKind::TimedOut), Some(std::io::ErrorKind::WouldBlock)] {
            let (mut w, mut out, mut err) = (Busy { got: vec![], room: 3, kind }, b"G1 X10\n".to_vec(), None);
            pump(&mut w, &mut out, &mut err);
            assert_eq!((w.got.as_slice(), out.as_slice(), &err), (b"G1 ".as_slice(), b"X10\n".as_slice(), &None), "{kind:?}");
            w.room = 99;
            pump(&mut w, &mut out, &mut err);
            assert_eq!((w.got.as_slice(), out.is_empty(), err), (b"G1 X10\n".as_slice(), true, None));
        }
        let (mut w, mut out, mut err) = (Busy { got: vec![], room: 0, kind: Some(std::io::ErrorKind::PermissionDenied) }, b"x".to_vec(), None);
        pump(&mut w, &mut out, &mut err);
        // "Access denied" on an open port is the port going away, and is said so (the system's words kept)
        assert!(err.as_deref().unwrap_or("").starts_with("the connection dropped (the system said \"") && out.is_empty(), "{err:?}");
        assert_eq!(dropped("Accesso negato."), "the connection dropped (the system said \"Accesso negato\")");
    }

    use super::*;

    #[test]
    fn the_ruidas_motion_settings_are_offered_only_when_plausible() {
        struct Nil;
        impl crate::ruida_link::Datagram for Nil {
            fn send(&mut self, _: &[u8]) {}
            fn recv(&mut self) -> Option<Vec<u8>> {
                None
            }
        }
        let mut l = Laser::default();
        l.ruida = Some(Ruida::with_link(Box::new(Nil), "test", Default::default()).unwrap());
        let set = |l: &mut Laser, v: [i64; 5]| l.ruida.as_mut().unwrap().settings = gburn_core::ruida::MOTION_SETTINGS.iter().copied().zip(v).collect();
        set(&mut l, [500_000, 400_000, 3_000_000, 2_000_000, 0]);
        // no cutting acceleration: the lower axis one
        assert_eq!(l.controller_motion(), Some((2000.0, 3000.0, [500.0, 400.0])));
        set(&mut l, [500_000, 400_000, 3_000_000, 2_000_000, 1_500_000]);
        assert_eq!(l.controller_motion().map(|m| m.0), Some(1500.0));
        set(&mut l, [500_000_000, 400_000, 3_000_000, 2_000_000, 0]); // 500 m/s: a wrong address, not offered
        assert_eq!(l.controller_motion(), None);
    }

    /// Marlin: no reset or $$, the position from M114, one line at a time, G91 G0 jogs, M410 to stop
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    /// xTool F1 (old firmware): port 8780 by default is the caller's; no reset / `?` / `$$`; lines whole, several in
    /// flight within 127 characters; jog / frame wrapped in `$L` … `$P`; Stop = `G0 S0`; silence fails the job
    fn an_xtool_f1_streams_grbl_like_lines_in_its_session() {
        use std::io::{BufRead, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        let mute = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mute2 = mute.clone();
        std::thread::spawn(move || {
            let (c, _) = lis.accept().unwrap();
            let mut w = c.try_clone().unwrap();
            for line in std::io::BufReader::new(c).split(b'\n').map_while(Result::ok) {
                seen2.lock().unwrap().push(String::from_utf8_lossy(&line).trim().to_string());
                if !mute2.load(std::sync::atomic::Ordering::SeqCst) {
                    let _ = w.write_all(b"ok\n");
                }
            }
        });
        let mut l = Laser::default();
        l.xtool = true;
        l.f1 = true;
        l.f1_ir = true;
        l.bed = [115.0, 115.0];
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        assert_eq!(l.f1_host, "127.0.0.1");
        let mut t = 0.0;
        let run = |l: &mut Laser, t: &mut f64, n: usize| {
            for _ in 0..n {
                *t += 0.05;
                l.tick(*t, 0.05);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        run(&mut l, &mut t, 5);
        assert!(!l.is_grbl() && l.is_gcode() && l.status.state == "Idle");
        let mut job: Vec<String> = ["$L", "G0 F180000", "M4 S0", "G1 F180000", "M114 S2", "G21", "G90"].map(String::from).to_vec();
        job.extend((0..40).map(|i| format!("G1 X{i} Y5 S200 F600")));
        job.extend(["G0 S0", "M6 P1", "$P"].map(String::from));
        l.start(&job, t);
        let mut most = 0;
        for _ in 0..300 {
            run(&mut l, &mut t, 1);
            most = most.max(l.sent - l.x_acked);
            assert!(l.x_fly.iter().sum::<usize>() <= 127);
            if l.job == Job::Done {
                break;
            }
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        assert!(most > 1, "several lines in flight");
        l.home();
        l.jog(3.0, 0.0, 1200.0);
        l.frame_path(&[gburn_core::pt(0.0, 0.0), gburn_core::pt(10.0, 0.0)], 6000.0, 0.0, None);
        run(&mut l, &mut t, 10);
        mute.store(true, std::sync::atomic::Ordering::SeqCst);
        l.start(&job, t);
        run(&mut l, &mut t, 120);
        assert_eq!(l.job, Job::Failed, "silence stops the job");
        assert!(l.alert.as_deref().unwrap_or("").contains("stopped answering"));
        l.f1_host = "0.0.0.0".into(); // the HTTP stop goes nowhere in a test
        l.stop();
        run(&mut l, &mut t, 10);
        let seen = seen.lock().unwrap().clone();
        assert!(!seen.iter().any(|s| s == "?" || s == "$$" || s.contains('\u{18}')), "{seen:?}");
        assert_eq!(seen.iter().filter(|s| *s == "G1 X39 Y5 S200 F600").count(), 1, "every line once, whole");
        assert!(seen.windows(3).any(|w| w == ["G90", "G0 X57.500 Y57.500", "G90"]), "home = the center inside a session: {seen:?}");
        assert!(seen.windows(3).any(|w| w == ["G91", "G0 X3.000 Y0.000", "G90"]));
        assert!(seen.windows(2).any(|w| w == ["M114 S2", "G21"]) && seen.iter().any(|s| s == "G1 X0.000 Y0.000 S0 F6000"));
        assert_eq!(seen.last().map(String::as_str), Some("G0 S0"), "Stop's beam-off line");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    /// xTool S1: no reset or $ commands, `?` → MPos, every line sent whole (spaces kept, M6 not a tool change), one at
    /// a time; M222 states and the lid reach the status; jog / frame are S0 moves; Stop is M108
    fn an_xtool_s1_streams_its_own_dialect_line_by_line() {
        use std::io::{BufRead, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            let (c, _) = lis.accept().unwrap();
            let mut w = c.try_clone().unwrap();
            for line in std::io::BufReader::new(c).split(b'\n').map_while(Result::ok) {
                let l = String::from_utf8_lossy(&line).trim().to_string();
                seen2.lock().unwrap().push(l.clone());
                let reply = match l.as_str() {
                    "?" => "MPos:12.5,30.0,0.0,0.0\nok\n".to_string(),
                    "M108" => "M108 ok\nM222 S18\nM222 S1\n".to_string(),
                    "M4" => "M15 A1 S1\nok\n".to_string(), // an unasked line before the ok: not an ack
                    _ => "ok\n".to_string(),
                };
                let _ = w.write_all(reply.as_bytes());
            }
        });
        let mut l = Laser::default();
        l.xtool = true;
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        let mut t = 0.0;
        let run = |l: &mut Laser, t: &mut f64, n: usize| {
            for _ in 0..n {
                *t += 0.05;
                l.tick(*t, 0.05);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        run(&mut l, &mut t, 30);
        assert_eq!(l.pos_mm(), (12.5, 30.0), "{:?}", l.log);
        assert!(!l.is_grbl() && l.is_gcode());
        let job: Vec<String> = ["G21", "G90", "M4", "M15 S1", "G1 X5 Y5 S200 F600", "M15 S0", "M5", "M6", "M7 S0 N0 D10"].iter().map(|s| s.to_string()).collect();
        l.start(&job, t);
        for _ in 0..300 {
            run(&mut l, &mut t, 1);
            assert!(l.sent <= l.x_acked + 1, "one line in flight");
            if l.job == Job::Done {
                break;
            }
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        assert_eq!(l.progress(), (9, 9));
        l.frame_path(&[gburn_core::pt(0.0, 0.0), gburn_core::pt(10.0, 0.0)], 6000.0, 0.0, None);
        run(&mut l, &mut t, 30); // (line by line, as a job)
        l.jog(3.0, 0.0, 1200.0);
        run(&mut l, &mut t, 5);
        l.job = Job::Running; // as if mid-job
        l.stop();
        run(&mut l, &mut t, 20);
        let seen = seen.lock().unwrap().clone();
        assert!(!seen.iter().any(|s| s.starts_with('$') || s.contains('\u{18}')), "no GRBL reset / settings: {seen:?}");
        let at = seen.iter().position(|s| s == "M4").unwrap();
        assert_eq!(&seen[at..at + 6], ["M4", "M15 S1", "G1 X5 Y5 S200 F600", "M15 S0", "M5", "M6"], "whole lines, M6 sent like any other");
        assert!(seen.windows(4).any(|w| w == ["M17 S1", "M106 S1", "G21 G90", "G1 X0.000 Y0.000 S0 F6000"]), "{seen:?}");
        assert!(seen.windows(3).any(|w| w == ["G91", "G1 X3.000 Y0.000 S0 F1200", "G90"]), "{seen:?}");
        assert!(seen.contains(&"M108".to_string()) && l.status.state == "Idle", "{}", l.status.state);
    }

    #[test]
    fn a_marlin_laser_streams_line_by_line_and_reports_its_position() {
        use std::io::{BufRead, Write};
        assert_eq!(marlin_pos("X:10.50 Y:-2.00 Z:0.00 E:0.00 Count X:840 Y:-160 Z:0"), Some((10.5, -2.0)));
        assert_eq!(marlin_pos("ok"), None);
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            let (c, _) = lis.accept().unwrap();
            let mut w = c.try_clone().unwrap();
            for line in std::io::BufReader::new(c).split(b'\n').map_while(Result::ok) {
                let l = String::from_utf8_lossy(&line).trim().to_string();
                seen2.lock().unwrap().push(l.clone());
                let reply = if l == "M114" { "X:1.00 Y:2.00 Z:0.00 E:0.00 Count X:80 Y:160 Z:0\nok\n".to_string() } else { "ok\n".to_string() };
                let _ = w.write_all(reply.as_bytes());
            }
        });
        let mut l = Laser::default();
        l.marlin = true;
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        let mut t = 0.0;
        let run = |l: &mut Laser, t: &mut f64, n: usize| {
            for _ in 0..n {
                *t += 0.05;
                l.tick(*t, 0.05);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        run(&mut l, &mut t, 30);
        assert_eq!(l.pos_mm(), (1.0, 2.0), "{:?}", l.log);
        assert!(l.status.valid && !l.is_grbl() && l.is_gcode());
        l.sync = true;
        let job: Vec<String> = ["G21", "G90", "M4 I S0", "G1 X5 Y5 F600 S200", "M5"].iter().map(|s| s.to_string()).collect();
        l.start(&job, t);
        for _ in 0..200 {
            run(&mut l, &mut t, 1);
            if l.job == Job::Done {
                break;
            }
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        // pause mid-job: the beam goes off (M5 / M107); resume switches it back on and the job still finishes
        // (long enough that lines are still held here when Pause is pressed: a few go ahead to the link)
        let job: Vec<String> = ["M4 I S0".to_string()].into_iter().chain((0..400).map(|i| format!("G1 X{} F600 S200", i % 50))).chain(["M5".to_string()]).collect();
        l.start(&job, t);
        while l.streamer.acked() < 2 {
            run(&mut l, &mut t, 1);
        }
        l.pause();
        run(&mut l, &mut t, 10);
        l.resume();
        for _ in 0..1000 {
            run(&mut l, &mut t, 1);
            if l.job == Job::Done {
                break;
            }
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        {
            let seen = seen.lock().unwrap();
            let p = seen.iter().position(|s| s == "M107").unwrap_or_else(|| panic!("{seen:?}"));
            assert_eq!(seen[p - 1], "M5");
            assert_eq!(seen[p + 1], "M4IS0", "switched back on before the next cut");
        }
        l.jog(3.0, 0.0, 1200.0);
        run(&mut l, &mut t, 10); // (a Stop drops what still waits)
        l.stop();
        run(&mut l, &mut t, 10);
        l.frame_path(&[gburn_core::pt(0.0, 0.0), gburn_core::pt(5.0, 0.0)], 1200.0, 0.0, None);
        run(&mut l, &mut t, 10);
        let seen = seen.lock().unwrap().clone();
        assert!(seen.windows(3).any(|w| w[0] == "G21" && w[1] == "G90" && w[2].starts_with("G1 X0.000")), "absolute before a frame: {seen:?}");
        assert!(!seen.iter().any(|s| s == "$$" || s.contains('\u{18}')), "no GRBL reset / settings: {seen:?}");
        assert!(seen.windows(3).any(|w| w[0] == "G91" && w[1] == "G0 X3.000 Y0.000 F1200" && w[2] == "G90"), "{seen:?}");
        assert!(seen.windows(4).any(|w| w == ["M410", "M5", "M107", "G90"]), "{seen:?}");
        let job_at = seen.iter().position(|s| s == "M4IS0").unwrap_or_else(|| panic!("{seen:?}")); // the streamer drops spaces; Marlin reads it
        assert!(!seen[job_at..seen.iter().position(|s| s == "M5").unwrap()].iter().any(|s| s == "M114"), "no polls mid-job");
    }

    /// network GRBL: the app's TCP link talks to a stand-in controller that answers "ok" per line
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_network_grbl_streams_a_job_over_tcp() {
        use std::io::{BufRead, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (c, _) = lis.accept().unwrap();
            let mut w = c.try_clone().unwrap();
            for line in std::io::BufReader::new(c).split(b'\n').map_while(Result::ok) {
                let l = String::from_utf8_lossy(&line).trim_matches(|ch: char| ch.is_control() || ch == '?').to_string();
                if !l.is_empty() {
                    let _ = w.write_all(if l == "$$" { b"$30=1000\r\nok\r\n".as_slice() } else { b"ok\r\n".as_slice() });
                }
            }
        });
        let mut l = Laser::default();
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        let job: Vec<String> = ["G21", "G90", "M4 S0", "G1 X5 Y5 F600 S300", "M5"].iter().map(|s| s.to_string()).collect();
        let mut t = 0.0;
        for _ in 0..50 {
            t += 0.02;
            l.tick(t, 0.02);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(l.s_max, 1000.0, "$$ answered over the network: {:?}", l.log);
        l.start(&job, t);
        for _ in 0..200 {
            t += 0.02;
            l.tick(t, 0.02);
            if l.job == Job::Done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        assert!(l.name().starts_with("GRBL at 127.0.0.1:"));
    }

    /// ticket #294: a picture's short lines ran slower than LaserGRBL because the job was only fed once a frame. The
    /// link's own thread keeps GRBL's buffer full: a 3000-line job finishes in a few seconds of slow frames, and the stand-in
    /// (which works through one line every 50 µs) never holds more than its 128 bytes unanswered.
    #[test]
    fn a_job_keeps_the_controllers_buffer_full_between_frames() {
        use std::io::{Read, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        let most = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most2 = most.clone();
        std::thread::spawn(move || {
            let (mut c, _) = lis.accept().unwrap();
            c.set_nonblocking(true).unwrap();
            let (mut held, mut buf) = (Vec::<u8>::new(), [0u8; 4096]);
            loop {
                match c.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => held.extend(buf[..n].iter().filter(|&&b| b != b'?')),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => return,
                }
                most2.fetch_max(held.len(), std::sync::atomic::Ordering::SeqCst);
                if let Some(i) = held.iter().position(|&b| b == b'\n') {
                    held.drain(..=i);
                    std::thread::sleep(std::time::Duration::from_micros(50));
                    if c.write_all(b"ok\r\n").is_err() {
                        return;
                    }
                } else {
                    std::thread::sleep(std::time::Duration::from_micros(50));
                }
            }
        });
        let mut l = Laser::default();
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        let mut t = 0.0;
        for _ in 0..10 {
            t += 0.02;
            l.tick(t, 0.02);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let job: Vec<String> = (0..3000).map(|i| format!("G1 X{}.{} S{}", i % 100, i % 10, i % 1000)).collect();
        l.start(&job, t);
        let mut frames = 0;
        while l.job == Job::Running && frames < 40 {
            t += 0.25;
            l.tick(t, 0.25);
            frames += 1;
            std::thread::sleep(std::time::Duration::from_millis(250)); // a hidden window's slow frames
        }
        assert_eq!(l.job, Job::Done, "{frames} frames: {:?}", l.progress());
        assert!(frames <= 20, "{frames} frames for 3000 lines (fed a frame at a time it took hundreds)");
        let most = most.load(std::sync::atomic::Ordering::SeqCst);
        assert!(most <= 128, "{most} bytes waited unanswered: GRBL's buffer would overflow");
    }

    /// $32 = 0 leaves the beam on in a feed hold: the spindle stop byte goes out once per pause (twice = on again), only
    /// after the hold is reported, never in laser mode
    #[test]
    fn a_pause_switches_the_beam_off_once_when_laser_mode_is_off() {
        struct Tape(std::sync::Arc<std::sync::Mutex<(Vec<u8>, Vec<u8>)>>);
        impl Link for Tape {
            fn send(&mut self, b: &[u8]) {
                self.0.lock().unwrap().0.extend(b);
            }
            fn recv(&mut self) -> Vec<u8> {
                std::mem::take(&mut self.0.lock().unwrap().1)
            }
            fn name(&self) -> String {
                "tape".into()
            }
        }
        for (mode, want) in [("$32=0", 1), ("$32=1", 0), ("", 0)] {
            let io = std::sync::Arc::new(std::sync::Mutex::new((Vec::new(), Vec::new())));
            let mut l = Laser::default();
            l.attach(Box::new(Tape(io.clone())), false);
            let mut t = 0.0;
            let mut say = |l: &mut Laser, s: &str| {
                io.lock().unwrap().1.extend(format!("{s}\r\n").bytes());
                t += 0.05;
                l.tick(t, 0.05);
            };
            let stops = || io.lock().unwrap().0.iter().filter(|b| **b == 0x9e).count();
            say(&mut l, mode);
            l.start(&(0..500).map(|i| format!("G1 X{i} S500 F600")).collect::<Vec<_>>(), 0.05);
            say(&mut l, "<Run|MPos:1,0,0>");
            for pauses in 1..=2 {
                l.pause();
                say(&mut l, "<Hold:1|MPos:1,0,0>");
                assert_eq!(stops(), (pauses - 1) * want, "{mode}: not before the hold is complete");
                (0..5).for_each(|_| say(&mut l, "<Hold:0|MPos:1,0,0>"));
                assert_eq!(stops(), pauses * want, "{mode}: once a pause");
                l.resume();
                (0..2).for_each(|_| say(&mut l, ""));
                l.pause(); // again at once, the old hold report must not count
                say(&mut l, "");
                assert_eq!(stops(), pauses * want, "{mode}");
                l.resume();
                say(&mut l, "<Run|MPos:2,0,0>");
            }
        }
    }

    /// an xTool S1 takes one line at a time and its link doesn't pace itself: fed only by the frames it got 20 lines a
    /// second. `Keeper` feeds it between them, still one line at a time, and Pause and Stop count from the frame they come in.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_keeper_feeds_an_xtool_between_slow_frames() {
        use std::io::{BufRead, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = lis.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let seen2 = seen.clone();
        std::thread::spawn(move || {
            let (c, _) = lis.accept().unwrap();
            let mut w = c.try_clone().unwrap();
            for line in std::io::BufReader::new(c).split(b'\n').map_while(Result::ok) {
                seen2.lock().unwrap().push(String::from_utf8_lossy(&line).trim().to_string());
                let _ = w.write_all(b"ok\n");
            }
        });
        let (keeper, t0) = (Keeper::new(), std::time::Instant::now());
        let mut l = Laser::default();
        l.xtool = true;
        l.connect_tcp(&format!("127.0.0.1:{port}")).unwrap();
        // a frame every 100 ms, the laser with the keeper in between
        let frame = |l: &mut Laser, f: &mut dyn FnMut(&mut Laser, f64)| {
            keeper.take(l);
            let t = t0.elapsed().as_secs_f64();
            l.tick(t, 0.1);
            assert!(l.sent <= l.x_acked + 1, "one line in flight");
            f(l, t);
            keeper.give(l, t);
            std::thread::sleep(std::time::Duration::from_millis(100));
        };
        let job: Vec<String> = (0..300).map(|i| format!("G1 X{i} S200 F600")).collect();
        frame(&mut l, &mut |l, t| l.start(&job, t));
        let mut frames = 0;
        let mut done = false;
        while !done && frames < 100 {
            frame(&mut l, &mut |l, _| done = l.job == Job::Done);
            frames += 1;
        }
        assert!(done && frames < 60, "{frames} frames for 300 lines (a line a frame took 300)");
        assert_eq!(seen.lock().unwrap().iter().filter(|s| s.starts_with("G1 X")).count(), 300, "every line once");
        frame(&mut l, &mut |l, t| l.start(&job, t));
        frame(&mut l, &mut |l, _| l.pause());
        let at = seen.lock().unwrap().iter().rposition(|s| s.starts_with("G1 X")).unwrap();
        (0..3).for_each(|_| frame(&mut l, &mut |_, _| {}));
        assert!(seen.lock().unwrap()[at + 1..].iter().all(|s| s == "M22 S1"), "nothing burns after Pause");
        frame(&mut l, &mut |l, _| l.resume());
        frame(&mut l, &mut |l, _| l.stop());
        (0..2).for_each(|_| frame(&mut l, &mut |_, _| {}));
        let seen = seen.lock().unwrap();
        let stop = seen.iter().position(|s| s == "M108").unwrap();
        assert!(seen[stop..].iter().all(|s| !s.starts_with("G1")), "nothing burns after Stop");
        assert!(seen[at + 1..stop].iter().any(|s| s.starts_with("G1")), "Resume went on");
    }

    /// the simulated laser runs a small job end to end through the same code a real GRBL would see
    #[test]
    fn the_simulated_laser_runs_a_job_and_reports_where_it_is() {
        let mut l = Laser::default();
        l.connect_sim([300.0, 200.0], 100.0);
        let mut t = 0.0;
        fn step(l: &mut Laser, t: &mut f64, n: usize) {
            for _ in 0..n {
                *t += 0.05;
                l.tick(*t, 0.05);
            }
        }
        step(&mut l, &mut t, 20);
        assert_eq!(l.status.state, "Idle", "{:?}", l.log);
        assert!(!l.settings.is_empty(), "$$ answered: {:?}", l.settings); // ponytail: the CNC sim has no $30; a real GRBL does
        l.jog(10.0, 5.0, 3000.0);
        step(&mut l, &mut t, 60);
        let (x, y) = l.pos_mm();
        assert!((x - 10.0).abs() < 0.01 && (y - 5.0).abs() < 0.01, "{x} {y}");
        let job: Vec<String> = ["G21", "G90", "M4 S0", "G0 X20 Y20", "G1 X40 Y20 F3000 S500", "G1 X40 Y40", "M5", "G0 X0 Y0"].iter().map(|s| s.to_string()).collect();
        l.start(&job, t);
        assert_eq!(l.job, Job::Running);
        step(&mut l, &mut t, 200);
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        assert_eq!(l.progress(), (8, 8));
        let (x, y) = l.pos_mm();
        assert!(x.abs() < 0.01 && y.abs() < 0.01, "{x} {y}");
        // overrides and settings
        l.realtime(grbl::SPINDLE_MINUS_10);
        l.realtime(grbl::FEED_PLUS_10);
        step(&mut l, &mut t, 5);
        assert_eq!((l.status.feed_ov, l.status.spindle_ov), (110, 90));
        let n = l.settings().len();
        l.write_setting(130, 321.5);
        step(&mut l, &mut t, 5);
        l.read_settings();
        step(&mut l, &mut t, 10);
        assert!(l.settings().len() >= n.min(1) && l.settings().iter().filter(|(k, _)| *k == 130).count() <= 1, "{:?}", l.settings());
        assert!(l.log.iter().any(|s| s == "> $130=321.5"), "{:?}", l.log);
        // a machine with 0,0 at the right: +10 mm on the design is −10 on the machine, and the position reads mirrored
        let (x_before, _) = l.pos_mm();
        l.mirror = [Some(300.0), None];
        assert!((l.pos_mm().0 - (300.0 - x_before)).abs() < 1e-6);
        l.jog(10.0, 0.0, 3000.0);
        assert!(l.log.iter().any(|s| s.starts_with("> $J=G91 G21 X-10.000")), "{:?}", l.log.iter().rev().take(2).collect::<Vec<_>>());
        step(&mut l, &mut t, 60);
        l.mirror = [None, None];
        // X / Y swapped: a design X jog goes out as Y
        l.swap = true;
        l.jog(5.0, 0.0, 3000.0);
        assert!(l.log.iter().any(|s| s.starts_with("> $J=G91 G21 X0.000 Y5.000")), "{:?}", l.log.iter().rev().take(2).collect::<Vec<_>>());
        step(&mut l, &mut t, 60);
        l.swap = false;
        // synchronous transfer: never more than one line waiting for its ok, and the job still finishes
        l.sync = true;
        l.start(&job, t);
        for _ in 0..300 {
            t += 0.05;
            l.tick(t, 0.05);
            assert!(l.sent <= l.streamer.acked() + 1, "{} sent, {} acked", l.sent, l.streamer.acked());
        }
        assert_eq!(l.job, Job::Done, "{:?}", l.log);
        l.sync = false;
        // stop drops a job
        l.start(&job, t);
        l.stop();
        assert_eq!(l.job, Job::None);
        step(&mut l, &mut t, 5);
        l.disconnect();
        assert!(!l.connected());
    }

    /// a network stand-in for a controller: `answer(n, line)` gives each line's reply after `delay` µs; it records the
    /// lines and the most bytes that waited unanswered. Realtime bytes are dropped (a reset empties what it holds)
    type Seen = std::sync::Arc<std::sync::Mutex<(Vec<String>, usize)>>;
    fn stand_in(delay: u64, answer: impl Fn(usize, &str) -> String + Send + 'static) -> (String, Seen) {
        use std::io::{Read, Write};
        let lis = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = lis.local_addr().unwrap().to_string();
        let seen: Seen = Default::default();
        let out = seen.clone();
        std::thread::spawn(move || {
            let (mut c, _) = lis.accept().unwrap();
            c.set_nonblocking(true).unwrap();
            let (mut held, mut buf) = (Vec::<u8>::new(), [0u8; 65536]);
            loop {
                match c.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => {
                        for &b in &buf[..n] {
                            match b {
                                b'?' | b'!' | b'~' => {}
                                0x18 => held.clear(),
                                _ => held.push(b),
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => return,
                }
                {
                    let mut s = seen.lock().unwrap();
                    s.1 = s.1.max(held.len());
                }
                std::thread::sleep(std::time::Duration::from_micros(delay));
                if let Some(i) = held.iter().position(|&b| b == b'\n') {
                    let line = String::from_utf8_lossy(&held[..i]).trim().to_string();
                    held.drain(..=i);
                    let reply = {
                        let mut s = seen.lock().unwrap();
                        s.0.push(line.clone());
                        answer(s.0.len(), &line)
                    };
                    if c.write_all(reply.as_bytes()).is_err() {
                        return;
                    }
                }
            }
        });
        (addr, out)
    }
    fn frames(l: &mut Laser, t: &mut f64, n: usize, ms: u64) {
        for _ in 0..n {
            *t += ms as f64 / 1000.0;
            l.tick(*t, ms as f64 / 1000.0);
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    }

    /// a refused line ends the job: the thousands of lines the link's thread already had must not go on burning
    #[test]
    fn a_refused_line_really_stops_the_job_with_the_beam_off() {
        let (addr, seen) = stand_in(100, |_, l| if l == "G1X5.5S5" { "error:20\n".into() } else { "ok\n".into() });
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 5, 10);
        let job: Vec<String> = (0..3000).map(|i| format!("G1 X{}.{} S{i}", i % 100, i % 10)).collect();
        l.start(&job, t);
        frames(&mut l, &mut t, 40, 20);
        assert_eq!(l.job, Job::Failed, "{:?}", l.log);
        let seen = seen.lock().unwrap().0.clone();
        assert!(seen.len() < 60, "{} lines ran after the job had failed", seen.len());
        assert_eq!(seen.last().map(String::as_str), Some("M5"), "the beam goes off last");
    }

    /// the report of December 25, 2026: a port that never answered took a Frame, and the Stop after it couldn't be confirmed
    #[test]
    fn a_port_that_never_answers_moves_nothing_and_says_so() {
        let (addr, seen) = stand_in(100, |_, _| String::new());
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 5, 10);
        assert!(l.unheard() && l.alert.is_none(), "{:?}", l.alert);
        l.jog(10.0, 0.0, 1000.0);
        assert_eq!(l.alert.take().as_deref(), Some(UNHEARD));
        frames(&mut l, &mut t, 5, 10);
        assert!(seen.lock().unwrap().0.iter().all(|s| !s.contains("$J")), "nothing went out");
        l.open_for = 7.0;
        frames(&mut l, &mut t, 2, 10);
        assert_eq!(l.alert.take().as_deref(), Some(UNHEARD), "said by itself");
        frames(&mut l, &mut t, 5, 10);
        assert!(l.alert.is_none(), "once");
        // the first word from it, and everything works
        l.on_line("<Idle|MPos:0.000,0.000,0.000|FS:0,0>");
        assert!(!l.unheard());
        l.jog(10.0, 0.0, 1000.0);
        assert!(l.alert.is_none());
        // a Stop nothing confirmed in time, and the board says it after all; without one it says nothing
        l.on_line("Grbl 1.1h ['$' for help]");
        assert!(l.alert.is_none());
        l.unsure = Some(1.0);
        l.on_line("<Run|MPos:0.000,0.000,0.000|FS:0,0>");
        assert!(l.alert.is_none(), "still moving");
        l.on_line("<Alarm|MPos:0.000,0.000,0.000|FS:0,0>");
        assert_eq!(l.alert.take().as_deref(), Some("The laser has confirmed the Stop now"));
        l.on_line("<Idle|MPos:0.000,0.000,0.000|FS:0,0>");
        assert!(l.alert.is_none(), "once");
    }

    /// a frame round a curved outline has more lines than a controller's input buffer holds
    #[test]
    fn a_job_survives_the_settings_box_and_a_silent_or_halted_laser_is_noticed() {
        let lines: Vec<String> = (0..400).map(|i| format!("G1 X{i} S100")).collect();
        // `$$` during a job is refused by GRBL, which ended the job
        let (addr, seen) = stand_in(2000, |_, l| if l == "$$" { "$30=1000\nok\n".into() } else { "ok\n<Run|MPos:0,0,0>\n".into() });
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 10, 10);
        l.start(&lines, t);
        frames(&mut l, &mut t, 5, 10);
        let kept = l.settings().len();
        l.read_settings();
        frames(&mut l, &mut t, 10, 10);
        assert!(l.job_state() == Job::Running && l.settings().len() == kept);
        assert_eq!(seen.lock().unwrap().0.iter().filter(|s| *s == "$$").count(), 1);
        l.stop();
        // a laser that says nothing any more
        let (addr, _) = stand_in(100, |n, _| if n < 20 { "ok\n".into() } else { String::new() });
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        frames(&mut l, &mut t, 10, 10);
        l.start(&lines, t);
        frames(&mut l, &mut t, 20, 10);
        assert!(l.alert.is_none(), "{:?}", l.alert);
        t += 6.0;
        frames(&mut l, &mut t, 2, 10);
        assert!(l.alert.take().is_some_and(|a| a.contains("hasn't answered")));
        frames(&mut l, &mut t, 5, 10);
        assert!(l.alert.is_none(), "said once");
        // Marlin halts: the job is over, not waiting for ever
        let (addr, _) = stand_in(100, |n, _| if n < 20 { "ok\n".into() } else { "Error:Printer halted. kill() called!\n".into() });
        let mut l = Laser::default();
        l.marlin = true;
        l.connect_tcp(&addr).unwrap();
        frames(&mut l, &mut t, 10, 10);
        l.start(&lines, t);
        frames(&mut l, &mut t, 60, 10);
        assert!(l.job_state() == Job::Failed && l.alert.as_ref().is_some_and(|a| a.contains("Printer halted")), "{:?} {:?}", l.job_state(), l.alert);
    }

    #[test]
    fn a_long_frame_never_overflows_the_controllers_buffer() {
        let pts: Vec<gburn_core::Pt> = (0..80).map(|i| gburn_core::pt(150.0 + 50.0 * (i as f64 * 0.08).cos(), 150.0 + 50.0 * (i as f64 * 0.08).sin())).collect();
        for marlin in [false, true] {
            let (addr, seen) = stand_in(300, |_, _| "ok\n".into());
            let mut l = Laser::default();
            l.marlin = marlin;
            l.connect_tcp(&addr).unwrap();
            let mut t = 0.0;
            frames(&mut l, &mut t, 5, 10);
            l.frame_path(&pts, 6000.0, 5.0, None);
            frames(&mut l, &mut t, 120, 10);
            let (lines, most) = seen.lock().unwrap().clone();
            assert!(most <= 128, "marlin {marlin}: {most} bytes waited");
            assert_eq!(lines.iter().filter(|s| s.starts_with("G1 ")).count(), 80, "marlin {marlin}");
            assert_eq!(lines.iter().rfind(|s| !s.starts_with("M114")).map(String::as_str), Some("M5 S0"), "marlin {marlin}: the beam goes off at the end");
        }
    }

    /// Marlin in constant power keeps its beam on when it runs out of lines: it can't wait for the app's next frame
    #[test]
    fn a_marlin_job_is_fed_between_frames_one_line_at_a_time() {
        let (addr, seen) = stand_in(100, |_, _| "ok\n".into());
        let mut l = Laser::default();
        l.marlin = true;
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 5, 10);
        l.sync = true;
        let job: Vec<String> = (0..400).map(|i| format!("G1 X{}.{} S200", i % 100, i % 10)).collect();
        l.start(&job, t);
        frames(&mut l, &mut t, 60, 50);
        assert_eq!(l.job, Job::Done, "{:?} after 3 s", l.progress());
        assert!(seen.lock().unwrap().1 <= 24, "more than one line waited");
        // Stop: what the link's thread still had is dropped, the quick stop goes out at once
        l.start(&job, t);
        frames(&mut l, &mut t, 2, 20);
        l.stop();
        frames(&mut l, &mut t, 10, 20);
        let lines = seen.lock().unwrap().0.clone();
        let at = lines.iter().position(|s| s == "M410").expect("M410");
        assert!(lines[at..].iter().all(|s| !s.starts_with("G1")), "cuts after Stop: {:?}", &lines[at..]);
    }

    /// a board that restarts as its port opens swallows the first `$$`: ask again after its banner, or $30 stays unknown
    #[test]
    fn the_settings_are_asked_for_again_after_the_boards_banner() {
        let (addr, _) = stand_in(100, |n, l| match (n, l) {
            (1, _) => "\r\nGrbl 1.1h ['$' for help]\r\n".into(),
            (_, "$$") => "$30=255\nok\n".into(),
            _ => "ok\n".into(),
        });
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 20, 10);
        assert_eq!(l.s_max, 255.0, "{:?}", l.log);
    }

    /// a file with a tool change: a laser has no tools, so the job goes on (it used to wait there for ever, beam on)
    #[test]
    fn a_tool_change_in_a_file_does_not_hang_the_job() {
        let (addr, seen) = stand_in(100, |_, _| "ok\n".into());
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 5, 10);
        l.start(&["M3 S500", "G1 X10 F600", "M6 T2", "G1 X20", "M5"].map(String::from), t);
        frames(&mut l, &mut t, 20, 10);
        assert_eq!(l.job, Job::Done, "{:?}", l.progress());
        assert_eq!(seen.lock().unwrap().0.last().map(String::as_str), Some("M5"));
    }

    /// an E-stop or a dip in the supply restarts the board while its USB chip stays on: the rest of the job must not
    /// follow. An alarm ends the job as well (after a hard limit GRBL answers nothing, and the job showed Running for ever)
    #[test]
    fn a_board_that_restarts_or_alarms_mid_job_gets_no_more_of_it() {
        for reply in ["\r\nGrbl 1.1h ['$' for help]\r\n", "ALARM:1\r\n"] {
            let quiet = std::sync::atomic::AtomicBool::new(false);
            let (addr, seen) = stand_in(100, move |_, l| {
                if l.starts_with("G1X50S") {
                    quiet.store(reply.starts_with("ALARM"), std::sync::atomic::Ordering::Relaxed);
                    return reply.into();
                }
                if quiet.load(std::sync::atomic::Ordering::Relaxed) { String::new() } else { "ok\n".into() }
            });
            let mut l = Laser::default();
            l.connect_tcp(&addr).unwrap();
            let mut t = 0.0;
            frames(&mut l, &mut t, 5, 10);
            let job: Vec<String> = (0..3000).map(|i| format!("G1 X{i} S500")).collect();
            l.start(&job, t);
            frames(&mut l, &mut t, 40, 20);
            assert_eq!(l.job, Job::Failed, "{reply:?} {:?}", l.log);
            assert!(l.alert.is_some(), "{reply:?}: said in the status bar");
            // what was in the controller's 128 bytes already may still be read, nothing after it
            let cuts = seen.lock().unwrap().0.iter().filter(|s| s.starts_with("G1")).count();
            assert!(cuts < 75, "{reply:?}: {cuts} lines went out");
        }
    }

    /// a USB port whose bytes leave slowly (`rate` a call) or not at all (0), with a GRBL (or Marlin) at the far end
    struct Wire {
        out: Vec<u8>,
        rate: usize,
        got: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        say: Vec<u8>,
        line: String,
        nap: std::sync::Arc<std::sync::Mutex<f64>>,
        /// the board answers, but later
        late: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }
    impl Link for Wire {
        fn asleep(&mut self) -> f64 {
            *self.nap.lock().unwrap()
        }
        fn send(&mut self, b: &[u8]) {
            self.out.extend_from_slice(b);
        }
        fn recv(&mut self) -> Vec<u8> {
            for c in self.out.drain(..self.rate.min(self.out.len())).collect::<Vec<_>>() {
                self.got.lock().unwrap().push(c);
                match c {
                    0x18 => {
                        self.line.clear();
                        self.say.extend(b"\r\nGrbl 1.1h ['$' for help]\r\n");
                    }
                    b'?' => self.say.extend(b"<Run|MPos:1.000,1.000,0.000|FS:600,500>\r\n"),
                    b'!' => {}
                    b'\n' => {
                        if self.line.starts_with("M114") {
                            self.say.extend(b"X:1.00 Y:1.00 Z:0.00 E:0.00 Count X:80 Y:80 Z:0\n");
                        }
                        self.line.clear();
                        self.say.extend(b"ok\n");
                    }
                    c => self.line.push(c as char),
                }
            }
            if self.late.load(std::sync::atomic::Ordering::Relaxed) {
                return Vec::new();
            }
            std::mem::take(&mut self.say)
        }
        fn name(&self) -> String {
            "Wire".into()
        }
        fn clear(&mut self) {
            self.out.clear();
        }
        fn unsent(&mut self) -> bool {
            !self.out.is_empty()
        }
    }

    /// the computer slept mid-job: the beam goes off and no line goes out until Resume, with a board that takes no notice
    /// of the hold as with one that answers late; then the job goes on, every line once
    #[test]
    fn a_job_waits_for_a_person_after_the_computer_slept() {
        use std::sync::{atomic::Ordering, Arc, Mutex};
        // (the four side by side: each waits most of its time)
        std::thread::scope(|s| {
            for (marlin, late) in [(false, false), (false, true), (true, false), (true, true)] {
                s.spawn(move || {
            let what = format!("marlin {marlin} late {late}");
            let (got, nap, mute) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0.0)), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            let mut l = Laser::default();
            l.marlin = marlin;
            l.attach(Box::new(Paced::new(Box::new(Wire { out: vec![], rate: 3, got: got.clone(), say: vec![], line: String::new(), nap: nap.clone(), late: mute.clone() }))), false);
            let mut t = 0.0;
            frames(&mut l, &mut t, 5, 30);
            const N: usize = 1500;
            let job: Vec<String> = std::iter::once("M4 S500".to_string()).chain((0..N).map(|i| format!("G1 X{i} F6000"))).chain(["M5".to_string()]).collect();
            l.start(&job, t);
            frames(&mut l, &mut t, 6, 10);
            assert_eq!(l.job, Job::Running, "{what}");
            let text = || String::from_utf8_lossy(&got.lock().unwrap()).replace(['?', '!', '~', '\u{18}'], "");
            let cuts = || text().lines().filter(|l| l.starts_with("G1")).count();
            mute.store(late, Ordering::Relaxed);
            // the link's thread wakes first and holds by itself, before the app has looked
            *nap.lock().unwrap() = 600.0;
            std::thread::sleep(std::time::Duration::from_millis(300)); // what the port had already goes out
            let held = cuts();
            assert!(held > 0 && held < N / 2, "{what}: {held}");
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert_eq!(cuts(), held, "{what}: lines went out by themselves");
            l.nap_test = 600.0;
            frames(&mut l, &mut t, 1, 10);
            assert_eq!((l.job, l.alert.as_deref()), (Job::Paused, Some(SLEPT)), "{what}");
            frames(&mut l, &mut t, 6, 30);
            mute.store(false, Ordering::Relaxed); // now the late answers come
            frames(&mut l, &mut t, 10, 30);
            assert_eq!(cuts(), held, "{what}: lines went out before Resume");
            let last = text().trim_end().to_string();
            assert!(last.ends_with(if marlin { "M5\nM107" } else { "M5" }), "{what}: beam off, {:?}", &last[last.len() - 40..]);
            assert!(marlin || got.lock().unwrap().contains(&b'!'), "{what}: the hold");
            l.resume();
            for _ in 0..800 { // (real time goes by here: a busy computer needs more turns)
                frames(&mut l, &mut t, 1, 30);
                if l.job == Job::Done {
                    break;
                }
            }
            assert_eq!(l.job, Job::Done, "{what}: {:?}", l.progress());
            // the laser is on again before the next cut, and every line went out once, in order
            let all = text();
            let rest = &all[all.find("\nM5\n").expect("the beam-off") + 4..];
            let on = rest.lines().find(|l| l.starts_with("M4") || l.starts_with("G1")).unwrap();
            assert_eq!(on.replace(' ', ""), if marlin { "M4S500" } else { "M4" }, "{what}");
            let xs: Vec<usize> = all.lines().filter_map(|l| l.strip_prefix("G1X")?.split('F').next()?.parse().ok()).collect();
            assert!(xs.iter().copied().eq(0..N), "{what}: {} cuts", xs.len());
                });
            }
        });
        // a sleep with nothing going on holds nothing back
        let (got, nap) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0.0)));
        let mut l = Laser::default();
        l.attach(Box::new(Paced::new(Box::new(Wire { out: vec![], rate: 9, got: got.clone(), say: vec![], line: String::new(), nap: nap.clone(), late: Default::default() }))), false);
        let mut t = 0.0;
        frames(&mut l, &mut t, 3, 30);
        (*nap.lock().unwrap(), l.nap_test) = (600.0, 600.0);
        frames(&mut l, &mut t, 3, 30);
        l.send_line("$J=G91 X1 F100");
        frames(&mut l, &mut t, 5, 30);
        assert!(String::from_utf8_lossy(&got.lock().unwrap()).contains("$J=G91"), "a jog after the sleep");
        assert!(asleep() >= -0.1);
    }

    /// Disconnect in the middle of a job: the reset overtakes what a slow port still holds; when nothing shows that the
    /// Stop arrived (a port that takes nothing), the screen says to check the laser
    #[test]
    fn disconnect_mid_job_stops_the_laser_or_says_to_check_it() {
        for (marlin, rate, quit) in [(false, 1, false), (false, 0, false), (true, 4, false), (true, 0, false), (false, 1, true), (false, 0, true)] {
            let got = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let mut l = Laser::default();
            l.marlin = marlin;
            l.attach(Box::new(Paced::new(Box::new(Wire { out: vec![], rate, got: got.clone(), say: vec![], line: String::new(), nap: Default::default(), late: Default::default() }))), false);
            l.sync = marlin;
            if marlin {
                l.link.as_mut().unwrap().pace(1);
            }
            let mut t = 0.0;
            frames(&mut l, &mut t, 5, 40);
            l.start(&(0..3000).map(|i| format!("G1 X{i} Y{i} S500 F6000")).collect::<Vec<_>>(), t);
            frames(&mut l, &mut t, 3, 30);
            let before = got.lock().unwrap().len();
            let what = format!("marlin {marlin} rate {rate} quit {quit}");
            if quit {
                assert_eq!(l.leave_now(t), rate > 0, "{what}");
            } else {
                l.leave();
                assert!(l.leaving(), "{what}");
                frames(&mut l, &mut t, 34, 50);
            }
            assert!(!l.connected() && !l.leaving(), "{what}");
            assert_eq!(l.alert.as_deref(), Some(if rate > 0 { "Stopped and disconnected" } else { STOP_UNSURE }), "{what}");
            let g = got.lock().unwrap();
            let after = String::from_utf8_lossy(&g[before..]).to_string();
            if marlin && rate > 0 {
                assert!(after.contains("M410") && after.contains("M5"), "{what}: {after:?}");
            } else if rate > 0 {
                let at = g[before..].iter().position(|&c| c == 0x18).expect("the reset went out");
                assert!(at < 60, "{what}: {at} bytes went before the reset");
                assert!(!after[at..].contains("G1"), "{what}: {after:?}");
            }
        }
        // Stop alone: the same warning, the connection stays
        for rate in [1, 0] {
            let mut l = Laser::default();
            l.attach(Box::new(Paced::new(Box::new(Wire { out: vec![], rate, got: Default::default(), say: vec![], line: String::new(), nap: Default::default(), late: Default::default() }))), false);
            let mut t = 0.0;
            frames(&mut l, &mut t, 5, 40);
            l.start(&(0..3000).map(|i| format!("G1 X{i} S500 F6000")).collect::<Vec<_>>(), t);
            frames(&mut l, &mut t, 3, 30);
            l.alert = None;
            l.stop_checked();
            frames(&mut l, &mut t, 70, 50);
            assert!(l.connected() && !l.leaving());
            assert_eq!(l.alert.as_deref(), (rate == 0).then_some(STOP_UNSURE), "Stop, rate {rate}");
        }
        // an idle laser disconnects at once, without a warning
        let mut l = Laser::default();
        l.connect_sim([400.0, 300.0], 100.0);
        frames(&mut l, &mut 0.0, 5, 1);
        l.alert = None;
        l.leave();
        assert!(!l.connected() && l.alert.is_none(), "{:?}", l.alert);
    }

    /// GRBL answers no status question while it homes, and a report asked for before `$H` can arrive after it, so the
    /// screen says Idle or Alarm (found by GCarve, December 30, 2026). Stop, Disconnect, closing the window and a crash
    /// reach the board as a reset all the same, before the port closes; and nothing switches a beam on.
    #[test]
    fn leaving_while_a_board_homes_still_sends_the_reset() {
        use std::io::{Read, Write};
        // (60 of 60 on December 30; side by side, a few of each, for every day)
        let one = |n: usize, how: &str| {
            let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = port.local_addr().unwrap().to_string();
            // (all bytes, how many had come when the reset did)
            let board = std::thread::spawn(move || {
                let (mut c, _) = port.accept().unwrap();
                let (mut all, mut line, mut homing, mut reset_at) = (Vec::new(), String::new(), false, None);
                let mut b = [0u8; 1];
                while c.read(&mut b).unwrap_or(0) == 1 {
                    all.push(b[0]);
                    match b[0] {
                        b'?' if !homing => drop(c.write_all(b"<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n")),
                        0x18 => {
                            reset_at.get_or_insert(all.len());
                            homing = false;
                            let _ = c.write_all(b"ALARM:6\r\nGrbl 1.1h ['$' for help]\r\n");
                        }
                        b'?' | b'!' | b'~' | 0x80.. => {}
                        b'\n' if line == "$H" => {
                            // the report of a question from before $H, late
                            let _ = c.write_all(if n.is_multiple_of(2) { b"<Idle|MPos:0.000,0.000,0.000|FS:0,0>\r\n" } else { b"<Alarm|MPos:0.000,0.000,0.000|FS:0,0>\r\n" });
                            (homing, reset_at) = (true, None);
                            all.clear();
                            line.clear();
                        }
                        b'\n' => {
                            line.clear();
                            let _ = c.write_all(b"ok\r\n");
                        }
                        ch => line.push(ch as char),
                    }
                }
                (all, homing, reset_at)
            });
            let mut l = Laser::default();
            l.connect_tcp(&addr).unwrap();
            let mut t = 0.0;
            frames(&mut l, &mut t, 12, 10);
            l.home();
            frames(&mut l, &mut t, 4 + n, 10);
            match how {
                "stop" => {
                    l.stop_checked();
                    frames(&mut l, &mut t, 20, 10);
                    assert!(l.connected());
                    l.disconnect();
                }
                "disconnect" => {
                    l.leave();
                    frames(&mut l, &mut t, 20, 10);
                }
                "quit" => drop(l.leave_now(t)),
                _ => {}
            }
            drop(l);
            let (all, homing, reset_at) = board.join().unwrap();
            let text = String::from_utf8_lossy(&all).to_string();
            assert!(reset_at.is_some() && !homing, "{how} {n}: the board homes on, it got {text:?}");
            assert!(!text.contains("M3") && !text.contains("M4") && !text.contains('S'), "{how} {n}: {text:?}");
        };
        let one = &one;
        std::thread::scope(|s| {
            for how in ["stop", "disconnect", "quit", "crash"] {
                s.spawn(move || [0, 3, 8].iter().for_each(|&n| one(n, how)));
            }
        });
    }

    /// how long a Stop takes on a real system port (`cargo test stop_times -- --ignored --nocapture`)
    #[cfg(unix)]
    #[test]
    #[ignore]
    fn stop_times() {
        use std::io::{Read, Write};
        for (name, leave) in [("slow", false), ("full", false), ("vanished", false), ("slow", true), ("full", true), ("vanished", true)] {
            let (mut board, mut port) = serialport::TTYPort::pair().unwrap();
            let _ = serialport::SerialPort::set_timeout(&mut port, std::time::Duration::from_millis(5)); // as `Serial::open`
            never_block(&port);
            let mut l = Laser::default();
            l.attach(Box::new(Paced::new(Box::new(Serial { port: Box::new(port), path: "pty".into(), err: None, out: Vec::new() }))), false);
            let reset: std::sync::Arc<std::sync::Mutex<Option<std::time::Instant>>> = Default::default();
            let seen = reset.clone();
            let quit = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (q, slow) = (quit.clone(), name == "slow");
            let th = std::thread::spawn(move || {
                // slow: a byte a millisecond, about 9600 baud, a GRBL that never answers a line but says Hello after a reset
                while !q.load(std::sync::atomic::Ordering::Relaxed) {
                    let mut b = [0u8; 1];
                    if slow && board.read(&mut b).unwrap_or(0) == 1 && b[0] == 0x18 {
                        seen.lock().unwrap().get_or_insert_with(std::time::Instant::now);
                        let _ = board.write_all(b"Grbl 1.1h\r\n");
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            });
            let mut t = 0.0;
            frames(&mut l, &mut t, 20, 16);
            l.start(&(0..3000).map(|i| format!("G1 X{i} S500 F6000")).collect::<Vec<_>>(), t);
            frames(&mut l, &mut t, 1, 16);
            if name == "full" {
                let k = l.link.as_mut().unwrap();
                k.pace(0);
                k.send(&[b'G'; 200_000]); // more than the port takes
                k.pace(127);
                frames(&mut l, &mut t, 10, 16);
            }
            if name == "vanished" {
                quit.store(true, std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            (l.alert, *reset.lock().unwrap()) = (None, None);
            let t0 = std::time::Instant::now();
            if leave { l.leave() } else { l.stop_checked() }
            let call = t0.elapsed();
            let (mut said, mut worst) = (None, 0.0f64);
            let mut last = t0;
            while t0.elapsed().as_secs_f64() < 3.0 {
                std::thread::sleep(std::time::Duration::from_millis(16));
                let n = std::time::Instant::now();
                l.tick(t + t0.elapsed().as_secs_f64(), (n - last).as_secs_f64());
                last = n;
                worst = worst.max(n.elapsed().as_secs_f64());
                if let Some(a) = l.alert.take().filter(|a| !a.starts_with("Stopping")) {
                    said.get_or_insert((t0.elapsed(), a));
                }
            }
            let out = reset.lock().unwrap().map(|r| r - t0);
            println!("{name:9}{} click {call:?}, reset at the board {out:?}, longest frame {:.0} ms, said {said:?}", if leave { "Disconnect" } else { "Stop      " }, worst * 1000.0);
            quit.store(true, std::sync::atomic::Ordering::Relaxed);
            th.join().unwrap();
        }
    }

    /// the operating system's own port, its buffer full because nobody reads: closing it ends within a second or so
    #[cfg(unix)]
    #[test]
    fn a_full_system_port_closes_without_hanging() {
        let (_board, port) = serialport::TTYPort::pair().unwrap();
        never_block(&port);
        let mut s = Serial { port: Box::new(port), path: "pty".into(), err: None, out: Vec::new() };
        s.send(&vec![b'G'; 200_000]);
        assert!(s.unsent() && s.err.is_none(), "{:?}", s.err);
        let p = Paced::new(Box::new(s));
        let t0 = std::time::Instant::now();
        drop(p);
        let took = t0.elapsed().as_secs_f64();
        assert!(took < 3.0, "{took} s");
    }

    /// the same for a Ruida: answers to questions sent after the Stop show that it arrived
    #[test]
    fn disconnect_mid_job_on_a_ruida_waits_for_an_answer() {
        use gburn_core::ruida;
        struct Port(std::rc::Rc<std::cell::RefCell<Vec<u8>>>, bool, bool, VecDeque<Vec<u8>>);
        unsafe impl Send for Port {} // the test never lends it to another thread
        impl crate::ruida_link::Datagram for Port {
            fn send(&mut self, b: &[u8]) {
                if !self.1 {
                    return;
                }
                let u = ruida::unswizzle(if self.2 { b } else { &b[2..] }, 0x88);
                self.0.borrow_mut().extend(&u);
                if !self.2 {
                    self.3.push_back(ruida::swizzle(&[0xCC], 0x88));
                }
                if u.starts_with(&[0xDA, 0x00]) {
                    self.3.push_back(ruida::swizzle(&[0xDA, 0x01, u[2], u[3], 0, 0, 0, 0, 0], 0x88));
                }
            }
            fn recv(&mut self) -> Option<Vec<u8>> {
                self.3.pop_front()
            }
            fn stream(&self) -> bool {
                self.2
            }
        }
        for (alive, usb) in [(true, true), (true, false), (false, true), (false, false)] {
            let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let mut l = Laser::default();
            l.ruida = Some(Ruida::with_link(Box::new(Port(got.clone(), alive, usb, VecDeque::new())), "test", Default::default()).unwrap());
            let mut t = 100.0;
            let mut run = |l: &mut Laser, n: usize| {
                for _ in 0..n {
                    t += 0.02;
                    l.tick(t, 0.02);
                }
            };
            run(&mut l, 30);
            l.start_rd(&[0xD8, 0x10, 0xE7, 0x00].repeat(2000), 100.6);
            run(&mut l, 2);
            got.borrow_mut().clear();
            l.leave();
            run(&mut l, 90);
            assert!(!l.connected());
            assert_eq!(l.alert.as_deref(), Some(if alive { "Stopped and disconnected" } else { STOP_UNSURE }), "alive {alive} usb {usb}");
            if alive {
                let stop = ruida::cmd_stop();
                assert!(got.borrow().windows(stop.len()).filter(|w| *w == &stop[..]).count() >= 3, "usb {usb}: the Stop, three times");
            }
        }
    }

    /// a Ruida still being sent when the computer slept: the Pause goes out, and not one packet of the job before Resume
    #[test]
    fn a_ruida_upload_waits_after_a_sleep() {
        use gburn_core::ruida;
        type Got = std::rc::Rc<std::cell::RefCell<Vec<Vec<u8>>>>;
        /// what arrived, USB?, answers held back?, answers
        struct Port(Got, bool, std::rc::Rc<std::cell::Cell<bool>>, VecDeque<Vec<u8>>);
        unsafe impl Send for Port {} // the test never lends it to another thread
        impl crate::ruida_link::Datagram for Port {
            fn send(&mut self, b: &[u8]) {
                let u = ruida::unswizzle(if self.1 { b } else { &b[2..] }, 0x88);
                if !self.1 {
                    self.3.push_back(ruida::swizzle(&[0xCC], 0x88));
                }
                if u.starts_with(&[0xDA, 0x00]) {
                    self.3.push_back(ruida::swizzle(&[0xDA, 0x01, u[2], u[3], 0, 0, 0, 0, 0], 0x88));
                }
                self.0.borrow_mut().push(u);
            }
            fn recv(&mut self) -> Option<Vec<u8>> {
                if self.2.get() { None } else { self.3.pop_front() }
            }
            fn stream(&self) -> bool {
                self.1
            }
            fn busy(&self) -> bool {
                self.1 && self.0.borrow().len() % 3 == 2 // takes a few packets a frame
            }
        }
        for (usb, late) in [(true, false), (false, false), (false, true)] {
            let what = format!("usb {usb} late {late}");
            let (got, mute): (Got, _) = (Default::default(), std::rc::Rc::new(std::cell::Cell::new(false)));
            let mut l = Laser::default();
            l.ruida = Some(Ruida::with_link(Box::new(Port(got.clone(), usb, mute.clone(), VecDeque::new())), "test", Default::default()).unwrap());
            let mut t = 100.0;
            let run = |l: &mut Laser, t: &mut f64, n: usize| {
                for _ in 0..n {
                    *t += 0.02;
                    l.tick(*t, 0.02);
                    got.borrow_mut().push(vec![]); // the port has room again
                }
            };
            let job = |got: &Got| got.borrow().iter().filter(|u| u.starts_with(&[0x88])).count();
            run(&mut l, &mut t, 60);
            let one: Vec<u8> = [vec![0x88], vec![1u8; 10]].concat();
            l.start_rd(&one.repeat(30_000), t);
            run(&mut l, &mut t, 8);
            assert!(job(&got) > 0 && l.sending(), "{what}: {} of the job", job(&got));
            mute.set(late);
            l.nap_test = 600.0;
            let before = job(&got);
            run(&mut l, &mut t, 60);
            mute.set(false);
            run(&mut l, &mut t, 60);
            assert_eq!(l.alert.as_deref(), Some(SLEPT), "{what}");
            assert!(got.borrow().iter().any(|u| *u == ruida::cmd_pause()), "{what}: the Pause");
            assert_eq!(job(&got), before, "{what}: job packets went out before Resume");
            l.resume();
            run(&mut l, &mut t, 60);
            assert!(job(&got) > before + 3 && l.job_state() == Job::Running, "{what}: goes on");
        }
    }

    /// Start while an outline frame is still going round, on the first job after connecting: the frame's lines fill the
    /// controller's buffer already
    #[test]
    fn a_job_started_during_a_frame_does_not_overflow_the_buffer() {
        let pts: Vec<gburn_core::Pt> = (0..80).map(|i| gburn_core::pt(150.0 + 50.0 * (i as f64 * 0.08).cos(), 150.0 + 50.0 * (i as f64 * 0.08).sin())).collect();
        let (addr, seen) = stand_in(4000, |_, _| "ok\n".into());
        let mut l = Laser::default();
        l.connect_tcp(&addr).unwrap();
        let mut t = 0.0;
        frames(&mut l, &mut t, 5, 20);
        l.frame_path(&pts, 6000.0, 0.0, None);
        frames(&mut l, &mut t, 2, 10);
        let job: Vec<String> = (0..60).map(|i| format!("G1 X{i}.5 Y{i}.5 S500")).collect();
        l.start(&job, t);
        frames(&mut l, &mut t, 60, 20);
        let (lines, most) = seen.lock().unwrap().clone();
        assert!(most <= 128, "{most} bytes waited");
        assert_eq!(lines.iter().filter(|s| s.starts_with("G1X")).count(), 60, "every job line, whole");
        assert_eq!(l.job, Job::Done);
    }
}
