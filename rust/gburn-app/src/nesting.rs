//! Arrange › Nest: which shapes make a part, the three ways to pack them, and the box that shows how far it is.
//! Nest by Shape is a long calculation (ticket #515: it froze the window for minutes), so it goes a little further each
//! frame (`nest_tick`; a thread would do on the desktop only) and changes the design once, at the end.

use super::*;
use gcarve_core::nest::{NestPart, NestPlacement, Nester};

const GAP: f64 = 3.0;

pub struct NestJob {
    nester: Nester,
    /// the shapes of each part
    items: Vec<Vec<i32>>,
    pages: bool,
    sheets: Vec<Vec<NestPlacement>>,
    left: usize,
    /// the bar never goes back (a new page starts with the parts that are left)
    shown: f32,
    /// the design it was started on
    gen: u64,
    page: usize,
}

fn area_of(o: &[Pt]) -> f64 {
    (0..o.len()).map(|k| (o[k], o[(k + 1) % o.len()])).map(|(p, q)| p.x * q.y - q.x * p.y).sum::<f64>().abs() / 2.0
}

/// The parts among `pool`: a group is one, and what lies inside a closed shape goes with it. (A hole in an ungrouped part
/// was a part of its own and was nested somewhere else.) With each its outline.
fn parts_of(doc: &Document, pool: &[i32]) -> Vec<(Vec<i32>, Vec<Pt>)> {
    let picked: std::collections::HashSet<i32> = pool.iter().copied().collect();
    let mut at: HashMap<i32, usize> = HashMap::new();
    let mut units: Vec<Vec<&gburn_core::Shape>> = Vec::new();
    for s in doc.shapes.iter().filter(|s| picked.contains(&s.id)) {
        let k = if s.group == 0 { None } else { at.get(&doc.root_group(s.group)).copied() };
        match k {
            Some(k) => units[k].push(s),
            None => {
                if s.group != 0 {
                    at.insert(doc.root_group(s.group), units.len());
                }
                units.push(vec![s]);
            }
        }
    }
    struct Unit {
        ids: Vec<i32>,
        b: gburn_core::Rect,
        first: Option<Pt>,
        outline: Vec<Pt>,
        closed: bool,
        area: f64,
    }
    let units: Vec<Unit> = units
        .into_iter()
        .map(|shapes| {
            let ids: Vec<i32> = shapes.iter().map(|s| s.id).collect();
            let b = doc.bounds_of(&ids);
            let outer = shapes.iter().filter(|s| s.contour.closed).map(|s| (Document::measure(&s.contour).1.abs(), *s)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, s)| s);
            // the largest closed shape is the outline when it holds all the rest; letters side by side, or lines that
            // stick out, take the hull
            let outer = outer.filter(|s| {
                let o = bounds(&s.contour);
                o.x0 <= b.x0 + 0.05 && o.y0 <= b.y0 + 0.05 && o.x1 >= b.x1 - 0.05 && o.y1 >= b.y1 - 0.05
            });
            let mut outline = match outer {
                Some(s) => flatten(&s.contour, 0.2),
                None => gburn_core::plan::convex_hull(&shapes.iter().flat_map(|s| flatten(&s.contour, 0.2)).collect::<Vec<_>>()),
            };
            if outline.len() > 1 && outline.first() == outline.last() {
                outline.pop();
            }
            if outline.len() < 3 {
                // a straight line has no inside: a hair of a box stands for it
                outline = vec![pt(b.x0 - 0.05, b.y0 - 0.05), pt(b.x1 + 0.05, b.y0 - 0.05), pt(b.x1 + 0.05, b.y1 + 0.05), pt(b.x0 - 0.05, b.y1 + 0.05)];
            }
            let area = area_of(&outline);
            let first = shapes.first().and_then(|s| s.contour.nodes.first()).map(|n| n.p);
            Unit { ids, b, first, outline, closed: outer.is_some(), area }
        })
        .collect();
    let same = |a: &gburn_core::Rect, b: &gburn_core::Rect| (a.x0 - b.x0).abs() < 0.05 && (a.y0 - b.y0).abs() < 0.05 && (a.x1 - b.x1).abs() < 0.05 && (a.y1 - b.y1).abs() < 0.05;
    let mut by_size: Vec<usize> = (0..units.len()).collect();
    by_size.sort_by(|&a, &b| units[b].area.total_cmp(&units[a].area));
    // largest first: each goes with the first one around it, else it is a part itself
    let mut roots: Vec<(usize, Vec<i32>)> = Vec::new();
    for i in by_size {
        let u = &units[i];
        let around = roots.iter_mut().find(|(r, _)| {
            let r = &units[*r];
            let o = &r.outline;
            r.closed && (same(&r.b, &u.b) || r.b.contains(&u.b) && u.first.is_some_and(|p| geom::point_in_poly(p, o.len(), |k| (o[k].x, o[k].y))))
        });
        match around {
            Some((_, ids)) => ids.extend(&u.ids),
            None => roots.push((i, u.ids.clone())),
        }
    }
    roots.sort_by_key(|(r, _)| *r);
    let mut units: Vec<Option<Unit>> = units.into_iter().map(Some).collect();
    roots.into_iter().filter_map(|(r, ids)| units[r].take().map(|u| (ids, u.outline))).collect()
}

/// What found no place stands in a column to the right of the bed, clear of what did.
fn beside(d: &mut Document, parts: &[&Vec<i32>]) {
    let (x, mut y) = (d.bed[0] + 10.0, 0.0);
    for ids in parts {
        let b = d.bounds_of(ids);
        d.transform(ids, &Affine::translate(x - b.x0, y - b.y0));
        y += b.h() + GAP;
    }
}

/// `n` parts for the script, no two the same: blobs, plates, combs, C shapes with a narrow mouth, stars and wedges, each
/// drawn at an angle of its own (edges that are parallel but for the last digit are what went wrong, December 26, 2026).
fn mix(n: usize) -> Vec<Contour> {
    (0..n)
        .map(|k| {
            let f = k as f64;
            let round = |m: usize, r: &dyn Fn(f64) -> f64| (0..m).map(|i| i as f64 * std::f64::consts::TAU / m as f64).map(|t| (r(t) * t.cos(), r(t) * t.sin())).collect::<Vec<_>>();
            let p: Vec<(f64, f64)> = match k % 6 {
                0 => round(120, &|t| 12.0 + 0.1 * f + 3.0 * (t * (3 + k % 4) as f64).sin()),
                1 => vec![(0.0, 0.0), (30.0 + f, 0.0), (30.0 + f, 11.0 + 0.3 * f), (0.0, 11.0 + 0.3 * f)],
                2 => {
                    let mut v = vec![(0.0, 0.0), (35.0, 0.0)];
                    for i in (0..4).rev() {
                        let (x, h) = (10.0 * i as f64, 14.0 + ((k + i) % 3) as f64 * 5.0 + 0.1 * f);
                        v.extend([(x + 5.0, h), (x, h)]);
                        if i > 0 {
                            v.extend([(x, 5.0), (x - 5.0, 5.0)]);
                        }
                    }
                    v
                }
                3 => {
                    let (s, m) = (25.0 + 0.4 * f, 2.0 + 0.1 * f);
                    let (w, h) = (s * 0.2, s * 0.5);
                    vec![(0.0, 0.0), (s, 0.0), (s, h - m), (s - w, h - m), (s - w, w), (w, w), (w, s - w), (s - w, s - w), (s - w, h + m), (s, h + m), (s, s), (0.0, s)]
                }
                4 => round(10, &|t| if (t * 5.0 / std::f64::consts::PI).round() as i32 % 2 == 0 { 17.0 + 0.2 * f } else { 6.0 }),
                _ => vec![(0.0, 0.0), (28.0 + 0.5 * f, 0.0), (0.0, 19.0 + 0.3 * f)],
            };
            let (s, c) = (k as f64 * std::f64::consts::FRAC_PI_4 / (1 + k % 3) as f64).sin_cos();
            let p: Vec<Pt> = p.iter().map(|&(x, y)| pt(c * x - s * y + 60.0 * f + 900.0, s * x + c * y)).collect();
            geom::make_polyline(&p, true)
        })
        .collect()
}

/// How far apart two closed outlines really are (0 = they touch or overlap): their drawn edges, nothing simplified.
fn distance(a: &[Pt], b: &[Pt]) -> f64 {
    let edges = |v: &[Pt]| (0..v.len()).map(|k| (v[k], v[(k + 1) % v.len()])).collect::<Vec<_>>();
    let inside = |q: Pt, v: &[Pt]| geom::point_in_poly(q, v.len(), |k| (v[k].x, v[k].y));
    let to = |q: Pt, (s, e): (Pt, Pt)| {
        let (dx, dy) = (e.x - s.x, e.y - s.y);
        let t = (((q.x - s.x) * dx + (q.y - s.y) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        (q.x - s.x - t * dx).hypot(q.y - s.y - t * dy)
    };
    let side = |(s, e): (Pt, Pt), q: Pt| (e.x - s.x) * (q.y - s.y) - (e.y - s.y) * (q.x - s.x);
    if inside(a[0], b) || inside(b[0], a) {
        return 0.0;
    }
    let (ea, eb) = (edges(a), edges(b));
    let mut d = f64::MAX;
    for &p in &ea {
        for &q in &eb {
            if side(p, q.0) * side(p, q.1) < 0.0 && side(q, p.0) * side(q, p.1) < 0.0 {
                return 0.0;
            }
            d = d.min(to(p.0, q)).min(to(q.0, p));
        }
    }
    d
}

impl App {
    /// The script (web smoke test too): mixes of 20 and 40 different parts, and six of each of six, nested by shape on one bed and over pages; every
    /// pair keeps the gap and nothing hangs over the edge. Gives the smallest distance found.
    pub fn nest_check(&mut self, ctx: &egui::Context) -> Result<f64, String> {
        let keep = (self.doc.clone(), std::mem::take(&mut self.sel));
        let mut least = f64::MAX;
        for (n, kinds, bed, cmd) in [(20, 20, [300.0, 200.0], "nestshape"), (40, 40, [400.0, 300.0], "nestshape"), (40, 40, [200.0, 150.0], "nestsheets"), (36, 6, [360.0, 300.0], "nestshape"), (36, 6, [200.0, 150.0], "nestsheets")] {
            self.doc = gburn_core::sample();
            (self.doc.bed, self.doc.shapes) = (bed, Vec::new());
            for (k, mut c) in mix(kinds).into_iter().cycle().take(n).enumerate() {
                // copies come apart, every other one turned half round
                if k >= kinds {
                    let m = Affine::translate(0.0, 80.0 * (k / kinds) as f64).then(&Affine::rotate(std::f64::consts::PI * (k / kinds % 2) as f64));
                    c = transformed(&c, &m);
                }
                self.doc.add(c, 0);
            }
            self.sel.clear();
            self.changed();
            self.run(ctx, cmd);
            self.nest_tick(300.0);
            let mut seen = 0;
            for page in 0..self.doc.page_count() {
                self.doc.switch_page(page);
                let all: Vec<Vec<Pt>> = self.doc.shapes.iter().map(|s| s.contour.nodes.iter().map(|q| q.p).collect()).collect();
                seen += all.len();
                if let Some(q) = all.iter().flatten().find(|q| q.x < GAP - 0.01 || q.y < GAP - 0.01 || q.x > bed[0] - GAP + 0.01 || q.y > bed[1] - GAP + 0.01) {
                    return Err(format!("{cmd} {n}: over the edge at {q:?} ({})", self.status));
                }
                for (i, a) in all.iter().enumerate() {
                    for (j, b) in all[..i].iter().enumerate() {
                        let d = distance(a, b);
                        least = least.min(d);
                        if d < GAP - 0.01 {
                            return Err(format!("{cmd} {n}, page {page}: parts {i} and {j} are {d:.3} mm apart, not {GAP}"));
                        }
                    }
                }
            }
            if seen != n || cmd == "nestsheets" && self.doc.page_count() < 2 {
                return Err(format!("{cmd} {n}: {seen} parts on {} pages ({})", self.doc.page_count(), self.status));
            }
        }
        (self.doc, self.sel) = keep;
        self.changed();
        Ok(least)
    }
    fn nest_parts(&mut self) -> Option<Vec<(Vec<i32>, Vec<Pt>)>> {
        let pool: Vec<i32> = if self.sel.is_empty() { self.doc.shapes.iter().filter(|s| !s.locked).map(|s| s.id).collect() } else { self.doc.with_groups(&self.sel) };
        let parts = parts_of(&self.doc, &pool);
        if parts.is_empty() {
            self.status = "Nothing to nest".into();
            return None;
        }
        Some(parts)
    }
    fn nothing_fits(&mut self) {
        let b = self.doc.bed;
        self.status = format!("Not nested: no part fits the bed ({} × {}), so nothing was moved. Is the bed size right?", self.fmt(b[0]), self.fmt(b[1]));
    }
    fn nested_status(&mut self, n: usize, left: usize, by_shape: bool) {
        self.status = match (left, by_shape) {
            (1.., _) => format!("{} parts nested; didn't fit: {left} (now to the right of the bed)", n - left),
            _ if n == 1 => "One part, so there was nothing to spread out (what lies inside a shape goes with it; select only the parts)".into(),
            (_, true) => format!("{n} parts nested by their shapes"),
            _ => format!("{n} parts nested on the bed"),
        };
    }
    /// by boxes, in rows
    pub fn nest(&mut self) {
        let Some(parts) = self.nest_parts() else { return };
        let boxes: Vec<vecops::NestItem> = parts.iter().map(|(g, _)| self.doc.bounds_of(g)).map(|b| vecops::NestItem { w: b.w(), h: b.h() }).collect();
        let places = vecops::nest_boxes(&boxes, self.doc.bed[0], self.doc.bed[1], GAP, GAP, true);
        let left: Vec<&Vec<i32>> = parts.iter().zip(&places).filter(|(_, p)| !p.placed).map(|((g, _), _)| g).collect();
        if left.len() == parts.len() {
            return self.nothing_fits();
        }
        self.edit(|d, _| {
            for ((g, _), p) in parts.iter().zip(&places).filter(|(_, p)| p.placed) {
                if p.rotated {
                    let b = d.bounds_of(g);
                    let c = pt((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
                    d.transform(g, &Affine::translate(c.x, c.y).then(&Affine::rotate(std::f64::consts::FRAC_PI_2)).then(&Affine::translate(-c.x, -c.y)));
                }
                let b = d.bounds_of(g);
                d.transform(g, &Affine::translate(p.x - b.x0, p.y - b.y0));
            }
            beside(d, &left);
        });
        self.nested_status(parts.len(), left.len(), false);
        // what the boxes hold is a good part empty: by their outlines the parts reach into each other (ticket #515: they
        // pressed this one, and judged nesting by it)
        let (full, held) = parts.iter().zip(&boxes).fold((0.0, 0.0), |(f, h), ((_, o), b)| (f + area_of(o), h + b.w * b.h));
        if parts.len() > 1 && full < held * 0.7 {
            self.status = match left.len() {
                0 => format!("{} parts nested in rows, by their boxes. Tighter: Arrange › Nest › Nest by Shape", parts.len()),
                n => format!("{} parts nested by their boxes; didn't fit: {n} (now to the right of the bed). Tighter: Arrange › Nest › Nest by Shape", parts.len() - n),
            };
        }
        self.zoom_extents();
    }
    /// by their true outlines; `pages`: what doesn't fit goes on to new pages (at most 20 in all)
    pub fn nest_by_shape(&mut self, pages: bool) {
        let Some(parts) = self.nest_parts() else { return };
        if parts.len() > 300 {
            self.status = "Over 300 parts: use Nest on the Bed (by boxes)".into();
            return;
        }
        let (items, parts): (Vec<Vec<i32>>, Vec<NestPart>) = parts.into_iter().map(|(ids, outline)| (ids, NestPart { outline })).unzip();
        let nester = Nester::new(&parts, self.doc.bed[0], self.doc.bed[1], GAP, GAP, 90, false, None);
        if (0..items.len()).all(|k| !nester.fits(k)) {
            return self.nothing_fits();
        }
        self.nesting = Some(NestJob { nester, left: items.len(), shown: 0.0, items, pages, sheets: Vec::new(), gen: self.gen, page: self.doc.page });
        self.status = String::new();
    }
    /// goes on for `budget` seconds (at least one step)
    pub fn nest_tick(&mut self, budget: f64) {
        let Some(mut job) = self.nesting.take() else { return };
        if (job.gen, job.page) != (self.gen, self.doc.page) {
            self.status = "Nesting stopped: the design changed meanwhile".into();
            return;
        }
        let end = laser::clock() + budget;
        loop {
            if job.nester.step() {
                let sheet = job.nester.placements().to_vec();
                let put = sheet.iter().filter(|p| p.placed).count();
                job.left -= put;
                if put > 0 {
                    job.sheets.push(sheet);
                }
                if !job.pages || job.left == 0 || put == 0 || job.sheets.len() == 20 {
                    return self.nested(job);
                }
                job.nester.next_sheet();
            }
            if laser::clock() >= end {
                break;
            }
        }
        self.nesting = Some(job);
    }
    fn nested(&mut self, job: NestJob) {
        self.action = if job.pages { "Nest by Shape over Pages" } else { "Nest by Shape" }.into();
        let (items, sheets) = (&job.items, &job.sheets);
        self.edit(|d, _| {
            for sheet in sheets {
                for (g, p) in items.iter().zip(sheet).filter(|(_, p)| p.placed) {
                    d.transform(g, &Affine::translate(p.offset.x, p.offset.y).then(&Affine::rotate(p.rotation)));
                }
            }
            let left: Vec<&Vec<i32>> = items.iter().enumerate().filter(|(k, _)| sheets.iter().all(|s| !s[*k].placed)).map(|(_, g)| g).collect();
            beside(d, &left);
            // every sheet after the first is a page of its own
            let mut more = Vec::new();
            for sheet in sheets.iter().skip(1) {
                let ids: std::collections::HashSet<i32> = items.iter().zip(sheet).filter(|(_, p)| p.placed).flat_map(|(g, _)| g.iter().copied()).collect();
                let (go, stay) = std::mem::take(&mut d.shapes).into_iter().partition(|s| ids.contains(&s.id));
                d.shapes = stay;
                more.push(go);
            }
            for shapes in more {
                d.add_page(false);
                d.shapes = shapes;
            }
        });
        self.nested_status(items.len(), job.left, true);
        if job.left == 0 && sheets.len() > 1 {
            self.status = format!("Nested over {} pages", sheets.len());
        }
        self.zoom_extents();
    }
    pub fn nest_dialog(&mut self, ctx: &egui::Context) {
        if self.nesting.is_none() {
            return;
        }
        ctx.request_repaint(); // also after the last bit: this frame was drawn before the parts moved
        // half of each frame where drawing is slow (an old PC, Remote Desktop): a sliver of it took minutes
        self.nest_tick(ctx.input(|i| i.stable_dt as f64 * 0.5).clamp(0.025, 0.25));
        let Some(job) = &mut self.nesting else { return };
        let (done, all) = job.nester.progress();
        let placed = job.items.len() - job.left; // on the sheets before this one
        let (done, all) = (placed + done, placed + all);
        let sheet = job.sheets.len() + 1;
        job.shown = job.shown.max(done as f32 / all.max(1) as f32);
        let shown = job.shown;
        let (mut open, mut stop) = (true, false);
        widgets::Dialog::new(tr("Nesting")).open(&mut open).width(300.0).show(ctx, |ui| {
            ui.add(egui::ProgressBar::new(shown).fill(theme::accent()));
            ui.add_space(4.0);
            let mut words = crate::i18n::msg(&format!("{done} of {all} parts"));
            if sheet > 1 {
                words = format!("{words} · {}", format_args!("{} {sheet}", tr("Page")));
            }
            ui.label(words);
            ui.add_space(8.0);
            stop = ui.add(widgets::Button::new(tr("Cancel"))).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        });
        if stop || !open {
            self.nesting = None;
            self.status = "Nesting cancelled: nothing was moved".into();
        }
    }
}

#[cfg(test)]
#[test]
fn the_distance_between_parts_is_the_real_one() {
    let sq = |x: f64, y: f64, s: f64| vec![pt(x, y), pt(x + s, y), pt(x + s, y + s), pt(x, y + s)];
    for (b, want) in [(sq(12.0, 0.0, 5.0), 2.0), (sq(13.0, 14.0, 5.0), 5.0), (sq(9.0, 9.0, 5.0), 0.0), (sq(2.0, 2.0, 3.0), 0.0), (vec![pt(-5.0, 4.0), pt(15.0, 4.0), pt(15.0, 6.0), pt(-5.0, 6.0)], 0.0)] {
        assert!((distance(&sq(0.0, 0.0, 10.0), &b) - want).abs() < 1e-9 && (distance(&b, &sq(0.0, 0.0, 10.0)) - want).abs() < 1e-9, "{b:?}");
    }
}
