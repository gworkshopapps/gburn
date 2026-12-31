//! The test patterns' units and labels (Laser › Tests)
use super::*;

fn app() -> App {
    store::freeze();
    let mut a = App::headless();
    (a.doc, a.machine, a.device) = (gburn_core::sample(), MachineSettings::default(), "Simulated laser".into());
    a.changed();
    a.layer = 0;
    a
}
fn cells(a: &App) -> Vec<&gburn_core::Layer> {
    a.doc.layers.iter().skip_while(|l| l.name != "Test labels").skip(1).collect()
}

/// typed in the unit Machine Settings and the design show, burnt in mm/s
#[test]
fn material_test_speeds_are_typed_in_the_shown_unit() {
    let speeds = |a: &App| cells(a).iter().map(|l| l.speed).collect::<Vec<_>>();
    let near = |a: Vec<f64>, b: [f64; 5]| assert!(a.chunks(5).zip(b).all(|(r, b)| r.len() == 5 && r.iter().all(|v| (v - b).abs() < 0.01)), "{a:?}");
    for (per_min, inches, first, name) in [(false, false, "100", "100 mm/s · 10%"), (true, false, "6000", "6000 mm/min · 10%"), (false, true, "3.93701", "3.94 in/s · 10%"), (true, true, "236.22", "236 in/min · 10%")] {
        let mut a = app();
        a.machine.per_min = per_min;
        if inches {
            a.convert_typed(true);
            a.doc.inches = true;
        }
        a.mt_sync();
        assert_eq!(a.mtest[0], first);
        a.material_test();
        near(speeds(&a), [100.0, 200.0, 300.0, 400.0, 500.0]);
        assert_eq!(cells(&a)[0].name, name);
        let b = bounds(&a.doc.shapes.iter().find(|s| s.layer == a.doc.layers.len() - 1).unwrap().contour);
        assert!((b.x1 - b.x0 - 10.0).abs() < 0.01, "a 10 mm cell in every unit: {}", b.x1 - b.x0);
    }
    // the unit changes with numbers typed: the same speeds, never the same digits
    let mut a = app();
    (a.mtest[0], a.mtest[1]) = ("50".into(), "12,5".into());
    a.machine.per_min = true;
    a.material_test();
    near(speeds(&a), [50.0, 40.625, 31.25, 21.875, 12.5]);
    // typed as mm/min
    let mut a = app();
    a.machine.per_min = true;
    a.mt_sync();
    (a.mtest[0], a.mtest[1]) = ("600".into(), "3000".into());
    a.material_test();
    near(speeds(&a), [10.0, 20.0, 30.0, 40.0, 50.0]);
    // the axes the other way round, and another parameter picked: its numbers are taken as they stand
    let mut a = app();
    (a.machine.per_min, a.mt_axes) = (true, (1, 0));
    a.mtest = ["10", "50", "5", "600", "3000", "5", "10"].map(String::from);
    a.material_test();
    let c = cells(&a);
    assert!((c[4].speed - 50.0).abs() < 1e-9 && c[4].power == 10.0 && c[24].power == 50.0, "{} {}", c[4].speed, c[24].power);
}

/// from the current layer until set, then kept, in every test
#[test]
fn test_labels_burn_as_set() {
    let make: [fn(&mut App); 4] = [App::material_test, App::focus_test, App::interval_test, App::scan_offset_test];
    let label = |a: &App| a.doc.layers.iter().find(|l| l.name == "Test labels").unwrap().clone();
    for (k, go) in make.into_iter().enumerate() {
        let mut a = app();
        let (speed, power, interval) = (a.doc.layers[0].speed, a.doc.layers[0].power, a.doc.layers[0].interval);
        go(&mut a);
        let l = label(&a);
        assert_eq!((l.mode, l.speed, l.power, l.interval), (Mode::Fill, speed, power, interval), "like the layer");
        // a layer that cuts: its speed, but the letters don't fall out
        let mut a = app();
        a.layer = a.doc.layers.iter().position(|l| l.mode == Mode::Line && l.power > 20.0).unwrap();
        let cut = a.doc.layers[a.layer].speed;
        go(&mut a);
        assert_eq!((label(&a).mode, label(&a).speed, label(&a).power), (Mode::Line, cut, 20.0));
        let mut a = app();
        a.prefs.test_labels = Some(TestLabels { fill: true, speed: 33.0, power: 12.0, interval: 0.2 });
        go(&mut a);
        let l = label(&a);
        if k == 3 {
            assert_eq!((l.speed, l.power), (speed, power), "no box shows it, so nothing kept from another test burns");
            continue;
        }
        assert_eq!((l.mode, l.speed, l.power, l.interval), (Mode::Fill, 33.0, 12.0, 0.2));
    }
    // kept with the settings, and a file that says nonsense can't burn it
    let p: Prefs = serde_json::from_str(&serde_json::to_string(&Prefs { test_labels: Some(TestLabels { fill: false, speed: 33.0, power: 12.0, interval: 0.2 }), ..Default::default() }).unwrap()).unwrap();
    assert_eq!(p.test_labels.unwrap().speed, 33.0);
    assert_eq!(serde_json::from_str::<Prefs>("{}").unwrap().test_labels, None);
    let mut a = app();
    a.prefs.test_labels = Some(TestLabels { fill: true, speed: -5.0, power: 900.0, interval: 0.0 });
    let l = a.label_layer(a.label_settings());
    assert_eq!((l.speed, l.power, l.interval), (0.1, 100.0, 0.02));
}

/// however long the unit makes them, labels stay off the cells and off each other
#[test]
fn material_test_labels_never_touch_the_cells_or_each_other() {
    for axes in [(0, 1), (1, 0), (4, 0), (2, 3), (5, 4)] {
        for (per_min, inches) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut a = app();
            (a.machine.per_min, a.mt_axes) = (per_min, axes);
            a.doc.inches = inches;
            a.convert_typed(inches);
            if !inches {
                a.mtest[6] = "10".into();
            }
            a.material_test();
            let li = a.doc.layers.iter().position(|l| l.name == "Test labels").unwrap();
            let of = |d: &Document, f: &dyn Fn(usize) -> bool| d.shapes.iter().filter(|s| f(s.layer)).map(|s| bounds(&s.contour)).collect::<Vec<_>>();
            let (cells, labels) = (of(&a.doc, &|l| l > li), of(&a.doc, &|l| l == li));
            assert!(cells.len() == 25 && labels.len() > 20);
            for l in &labels {
                assert!(cells.iter().all(|c| l.x1 < c.x0 || l.x0 > c.x1 || l.y1 < c.y0 || l.y0 > c.y1), "{axes:?} {per_min} {inches}: {l:?}");
            }
            // each column's label ends before the next column starts
            let top = cells.iter().map(|c| c.y1).fold(f64::MIN, f64::max);
            let mut xs: Vec<f64> = cells.iter().map(|c| c.x0).collect();
            xs.sort_by(f64::total_cmp);
            xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            for l in labels.iter().filter(|l| l.y0 >= top) {
                let k = xs.iter().rposition(|x| *x <= l.x0 + 1e-6).unwrap();
                assert!(k + 1 == xs.len() || l.x1 < xs[k + 1], "{axes:?} {per_min} {inches}: a column label runs into the next");
            }
        }
    }
}

/// an outline without points (a damaged design file) is left out: it ended the app inside the offset
#[test]
fn offset_shapes_leaves_out_an_outline_without_points() {
    for closed in [false, true] {
        for together in [false, true] {
            let mut a = app();
            let bad = a.doc.add(Contour { nodes: Vec::new(), closed }, 0);
            a.sel = a.doc.shapes.iter().map(|s| s.id).collect();
            (a.offset, a.offset_opts) = ("0.5".into(), [false, true, false, together]);
            let n = a.doc.shapes.len();
            a.offset_shapes();
            assert!(a.doc.shapes.len() > n && a.doc.find(bad).is_some(), "{closed} {together}: {}", a.status);
        }
    }
}
