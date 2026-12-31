//! Dev tool before a release: random designs and every file given, written as jobs for each kind of controller, one line with
//! a fingerprint per job. Run it (in parts side by side: 0-300, 300-600 …) on the old and the new code and `diff` the two: only what was meant to change may differ.
//! `cargo run --release -p gburn-core --example job_prints -- 0-300 [file.gburn file.svg …]`
//! (only fields and functions both versions have; `F` in a line = Fill + Line with powers of their own, `O` = own powers)
use gburn_core::galvo::{job_list, GalvoOptions, LayerGalvo};
use gburn_core::gcode::{gcode, Flavor, GcodeOptions};
use gburn_core::geom::{make_ellipse, make_polyline, make_rect};
use gburn_core::k40::{job_egv, K40Options};
use gburn_core::plan::{plan, Machine};
use gburn_core::ruida::{rd_commands, RdOptions};
use gburn_core::{pt, Document, Layer, Mode};

struct Dice(u64);
impl Dice {
    fn n(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
    fn one(&mut self, n: u64) -> bool {
        self.n(n) == 0
    }
    fn f(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.n(1000) as f64 / 1000.0
    }
}
fn print(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf29ce484222325, |h, c| (h ^ *c as u64).wrapping_mul(0x100000001b3))
}
fn jobs(name: &str, d: &Document, m: Machine) {
    let j = d.for_job();
    let p = plan(&j, m);
    let own = d.shapes.iter().any(|s| s.power.is_some_and(|p| p != 100.0));
    let fill_line = d.shapes.iter().any(|s| s.power.is_some_and(|p| p != 100.0) && std::iter::once(&d.layers[s.layer]).chain(&d.layers[s.layer].subs).any(|l| l.mode == Mode::FillLine));
    let mut all: Vec<u64> = [Flavor::Grbl, Flavor::Smoothie, Flavor::Marlin, Flavor::Rrf, Flavor::MarlinFan]
        .into_iter()
        .enumerate()
        .map(|(k, flavor)| {
            let o = GcodeOptions { flavor, dynamic: k != 1, blank_g0: k == 0, origin: (k == 3).then(|| pt(5.0, 5.0)), scan_offsets: if k == 2 { vec![(100.0, 0.1)] } else { vec![] }, ..Default::default() };
            print(gcode(&j, &p, o).as_bytes())
        })
        .collect();
    all.push(print(&rd_commands(&j, &p, &RdOptions { bed: d.bed, ..Default::default() })));
    let (l, _) = job_list(&j, &p, &GalvoOptions { field_mm: d.bed[0], ..Default::default() }, &|i| LayerGalvo { freq_khz: j.layers[i].freq_khz, pulse_width: j.layers[i].pulse_ns as u16 });
    all.push(print(&l.packets().concat()));
    all.push(print(job_egv(&j, &p, &K40Options { bed: d.bed, home_after: true, ppi: own }, (0, 0)).0.as_bytes()));
    println!("{name} {}{} {} {all:x?}", if own { "O" } else { "-" }, if fill_line { "F" } else { "-" }, p.strokes.len());
}
fn random(seed: u64) -> (Document, Machine) {
    let mut r = Dice(seed.wrapping_mul(7919) + 1);
    let mut d = Document::default();
    d.bed = [300.0, 300.0];
    let layer = |r: &mut Dice| {
        let mode = [Mode::Line, Mode::Fill, Mode::FillLine, Mode::Offset][r.n(4) as usize];
        let mut l = Layer::new("L", [r.n(255) as u8, 0, 0], mode, r.f(5.0, 300.0), r.f(5.0, 100.0));
        l.interval = r.f(0.8, 3.0);
        l.angle = r.f(0.0, 180.0);
        l.passes = 1 + r.n(3) as u32;
        (l.cross, l.fill_each, l.flood, l.one_way, l.even_lines, l.inner_first) = (r.one(5), r.one(5), r.one(6), r.one(6), r.one(6), r.one(2));
        let mut some = |v: &mut f64, a: f64, b: f64, n: u64| if r.one(n) { *v = r.f(a, b) };
        some(&mut l.kerf, -0.3, 0.3, 4);
        some(&mut l.overscan, 0.5, 4.0, 4);
        some(&mut l.angle_step, 10.0, 90.0, 5);
        some(&mut l.lead_in, 0.5, 3.0, 5);
        some(&mut l.lead_out, 0.5, 3.0, 6);
        some(&mut l.overcut, 0.5, 3.0, 6);
        some(&mut l.z_step, -1.0, 1.0, 6);
        some(&mut l.ramp, 1.0, 4.0, 7);
        some(&mut l.dot_width, 0.05, 0.3, 7);
        some(&mut l.hatch_inset, 0.1, 1.0, 7);
        some(&mut l.pause_end, 50.0, 200.0, 7);
        some(&mut l.power_min, 0.0, 5.0, 4);
        l.loops = if r.one(6) { 1 + r.n(3) as u32 } else { 0 };
        l.tabs = if r.one(6) { 1 + r.n(4) as u32 } else { 0 };
        l
    };
    d.layers = (0..1 + r.n(3)).map(|_| layer(&mut r)).collect();
    for i in 0..d.layers.len() {
        if r.one(4) {
            let s = layer(&mut r);
            d.layers[i].subs.push(s);
            d.layers[i].global_passes = 1 + r.n(2) as u32;
        }
    }
    let powers = r.one(2);
    for _ in 0..1 + r.n(7) {
        let (x, y, w, h) = (r.f(5.0, 200.0), r.f(5.0, 200.0), r.f(4.0, 80.0), r.f(4.0, 80.0));
        let c = match r.n(4) {
            0 => make_ellipse(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0),
            1 => make_polyline(&[pt(x, y), pt(x + w, y + h / 3.0), pt(x + w / 2.0, y + h)], r.one(2)),
            _ => make_rect(x, y, x + w, y + h),
        };
        let l = r.n(d.layers.len() as u64) as usize;
        let id = d.add(c, l);
        let hole = r.one(3).then(|| d.add(make_ellipse(x + w / 2.0, y + h / 2.0, w / 5.0, h / 5.0), l));
        for id in std::iter::once(id).chain(hole) {
            let (own, prio, group) = (powers && r.one(2), r.one(6), r.one(4));
            let s = d.find_mut(id).unwrap();
            s.power = own.then(|| 20.0 + 10.0 * r.n(7) as f64);
            s.priority = prio as i32;
            s.group = group as i32;
        }
    }
    let m = Machine { optimize: !r.one(4), by_group: r.one(5), remove_overlap: r.one(6), corners: r.one(5), fewer_turns: r.one(6), backlash: r.one(6), sweep: r.n(5) as u8, ..Default::default() };
    (d, m)
}
fn main() {
    let mut a = std::env::args().skip(1);
    let range = a.next().unwrap_or("0-1000".into());
    let (from, to) = range.split_once('-').and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse().ok()?))).unwrap_or((0, 0));
    for s in from..to {
        let (d, m) = random(s);
        jobs(&s.to_string(), &d, m);
    }
    for f in a {
        let b = std::fs::read(&f).expect("read");
        let mut d = Document::default();
        match f.rsplit('.').next().unwrap_or("") {
            "gburn" => d = Document::from_json(&String::from_utf8_lossy(&b)).expect("design"),
            e => match d.import_bytes(e, &b) {
                Ok(_) => {}
                Err(e) => {
                    println!("{:x} {e}", print(f.as_bytes()));
                    continue;
                }
            },
        }
        jobs(&format!("file{:x}", print(f.as_bytes()) as u16), &d, Machine::default());
    }
}
