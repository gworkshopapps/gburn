//! Work that went at Start or with a clean-up (reviews C and D of December 30, 2026; fixed in 0.4.61).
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

fn text(a: &mut App, words: &str) -> Vec<i32> {
    (a.text.0, a.text2.3) = (words.into(), false);
    a.place_text();
    a.sel.clone()
}

fn words(a: &App) -> Vec<String> {
    let mut seen: Vec<(i32, String)> = Vec::new();
    for s in &a.doc.shapes {
        if let Some(t) = &s.text {
            if !seen.iter().any(|x| x.0 == s.group && x.1 == t.text) {
                seen.push((s.group, t.text.clone()));
            }
        }
    }
    seen.into_iter().map(|x| x.1).collect()
}

#[test]
fn auto_group_round_two_texts_loses_one_at_the_next_start() {
    let (mut a, ctx) = app();
    a.center = pt(100.0, 100.0);
    text(&mut a, "No {n}");
    a.center = pt(100.0, 60.0);
    text(&mut a, "ABC");
    rect(&mut a, 20.0, 20.0, 160.0, 120.0, 1);
    a.sel.clear();
    a.run(&ctx, "autogroup");
    assert_eq!(words(&a), ["No {n}", "ABC"]);
    a.connect();
    a.run(&ctx, "start");
    let mut left = words(&a);
    left.sort(); // (the stamped one is drawn anew, last)
    assert_eq!(left, ["ABC", "No {n}"], "{}", a.status);
}

#[test]
fn delete_duplicates_deletes_one_arm_of_a_cross() {
    let (mut a, ctx) = app();
    a.doc.add(geom::make_polyline(&[pt(0.0, 0.0), pt(20.0, 20.0)], false), 1);
    a.doc.add(geom::make_polyline(&[pt(0.0, 20.0), pt(20.0, 0.0)], false), 1);
    a.run(&ctx, "dedupe");
    assert_eq!(a.doc.shapes.len(), 2, "an X has two different arms: {}", a.status);
}

#[test]
fn deleting_specks_deletes_a_name_that_is_empty_in_this_row() {
    let (mut a, ctx) = app();
    a.merge = gburn_core::text::Merge::parse("name,no\nAnn,1\n,2\nBob,3\n");
    text(&mut a, "{name}");
    a.run(&ctx, "csvnext");
    assert!(a.doc.shapes.iter().all(|s| s.is_blank_text()));
    a.run(&ctx, "dedupe");
    a.run(&ctx, "csvnext");
    assert!(a.doc.shapes.iter().any(|s| s.text.is_some()), "row 3 is Bob, and there is no text any more");
}

#[test]
fn a_material_list_from_a_newer_gburn_is_not_written_over() {
    if let Ok(f) = std::env::var("REV_C_CHILD") {
        store::set_app("GBurnTests");
        assert!(std::env::var("GBURNTESTS_MATERIALS_FILE").as_deref() == Ok(f.as_str()));
        let mine = Preset { name: "new".into(), mode: Mode::Line, speed: 1.0, power: 1.0, passes: 1, interval: 0.1, material: String::new(), thickness: String::new(), layer: None };
        // what "Save to the Material Library" does (the list in memory came from the same file: empty)
        let mut list: Vec<Preset> = kept_list("materials").unwrap_or_default();
        list.push(mine);
        assert!(keep_list("materials", &list));
        return;
    }
    let dir = std::env::temp_dir().join(format!("gburn-revc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("materials");
    // two good entries and one with a layer mode this version doesn't know
    let e = |n: &str, m: &str| format!("{{\"name\":\"{n}\",\"mode\":\"{m}\",\"speed\":10.0,\"power\":50.0,\"passes\":1,\"interval\":0.1}}");
    std::fs::write(&f, format!("[{},{},{}]", e("birch", "Line"), e("oak", "Fill"), e("glass", "Frost"))).unwrap();
    let me = std::thread::current().name().unwrap().to_string();
    let o = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", &me]).env("REV_C_CHILD", &f).env("GBURNTESTS_MATERIALS_FILE", &f).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    let all: String = std::fs::read_dir(&dir).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(all.contains("birch") && all.contains("oak") && all.contains("Frost") && all.contains("\"new\""), "all that is left in the folder: {all}");
}

/// what is a duplicate still goes: drawn the other way round, begun at another corner, a circle
#[test]
fn delete_duplicates_still_finds_real_ones() {
    let (mut a, ctx) = app();
    let r = geom::make_rect(0.0, 0.0, 30.0, 20.0);
    let mut back = r.clone();
    geom::reverse(&mut back);
    let mut turned = r.clone();
    turned.nodes.rotate_left(2);
    let round = geom::make_ellipse(80.0, 50.0, 10.0, 10.0);
    for c in [r, back, turned, round.clone(), round] {
        a.doc.add(c, 1);
    }
    a.run(&ctx, "dedupe");
    assert_eq!(a.doc.shapes.len(), 2, "{}", a.status);
    // two halves of a circle that lie on each other's box, and a square in the other's place
    a.doc.shapes.clear();
    a.doc.add(geom::make_polyline(&[pt(0.0, 0.0), pt(10.0, 10.0), pt(20.0, 0.0)], false), 1);
    a.doc.add(geom::make_polyline(&[pt(0.0, 10.0), pt(10.0, 0.0), pt(20.0, 10.0)], false), 1);
    a.run(&ctx, "dedupe");
    assert_eq!(a.doc.shapes.len(), 2, "{}", a.status);
}

/// Auto-Group: once is enough, and what was grouped already isn't taken apart
#[test]
fn auto_group_twice_changes_nothing_more() {
    let (mut a, ctx) = app();
    rect(&mut a, 0.0, 0.0, 50.0, 50.0, 1);
    rect(&mut a, 10.0, 10.0, 10.0, 10.0, 1);
    rect(&mut a, 100.0, 0.0, 50.0, 50.0, 1);
    a.run(&ctx, "autogroup");
    let once = a.doc.to_json();
    assert!(a.doc.shapes[0].group != 0 && a.doc.shapes[0].group == a.doc.shapes[1].group && a.doc.shapes[2].group == 0);
    a.sel.clear();
    a.run(&ctx, "autogroup");
    assert_eq!(a.doc.to_json(), once);
}
