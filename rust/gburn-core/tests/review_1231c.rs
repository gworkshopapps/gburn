//! Review of December 30, 2026: LightBurn projects and libraries come in as LightBurn burns them (fixed in 0.4.59).
use gburn_core::geom::{make_rect, pt};
use gburn_core::{default_layer, Document, Layer, Mode};

fn lb(settings: &str, shapes: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<LightBurnProject AppVersion=\"1.7.08\" FormatVersion=\"1\" MirrorX=\"False\" MirrorY=\"False\">\n{settings}\n{shapes}\n</LightBurnProject>")
}
/// a setting as LightBurn 1.7 writes it (tags and order from the owner's own files)
fn cut(kind: &str, i: usize, name: &str, power: f64, speed: f64, more: &str) -> String {
    format!("<CutSetting type=\"{kind}\"><index Value=\"{i}\"/><name Value=\"{name}\"/><maxPower Value=\"{power}\"/><maxPower2 Value=\"20\"/><speed Value=\"{speed}\"/><priority Value=\"{i}\"/>{more}</CutSetting>\n")
}
fn rect(i: usize, x: f64, attrs: &str) -> String {
    format!("<Shape Type=\"Rect\" CutIndex=\"{i}\" W=\"10\" H=\"10\" Cr=\"0\"{attrs}><XForm>1 0 0 1 {x} 5</XForm></Shape>\n")
}
/// what the app has when File › Open brings in a file: `App::empty_design`
fn opened(ext: &str, text: &str) -> (Document, String) {
    let mut d = Document::default();
    let (_, note) = d.import_bytes(ext, text.as_bytes()).unwrap();
    (d, note)
}
fn with(layers: Vec<Layer>) -> Document {
    let mut d = Document::default();
    d.layers = layers;
    d
}
fn of(d: &Document, k: usize) -> &Layer {
    &d.layers[d.shapes[k].layer]
}

#[test]
fn lbrn_two_settings_with_one_name_stay_two_layers() {
    let f = lb(&(cut("Cut", 1, "Cut", 20.0, 100.0, "") + &cut("Cut", 2, "Cut", 90.0, 8.0, "")), &(rect(1, 5.0, "") + &rect(2, 30.0, "")));
    let (d, note) = opened("lbrn2", &f);
    assert_eq!([(of(&d, 0).speed, of(&d, 0).power), (of(&d, 1).speed, of(&d, 1).power)], [(100.0, 20.0), (8.0, 90.0)], "note: {note}");
}

#[test]
fn lbrn_a_layer_named_engrave_keeps_its_settings() {
    let f = lb(&cut("Cut", 0, "Engrave", 12.0, 77.0, ""), &rect(0, 5.0, ""));
    let (d, note) = opened("lbrn2", &f);
    let l = of(&d, 0);
    assert_eq!((l.mode, l.speed, l.power), (Mode::Line, 77.0, 12.0), "note: {note}");
}

#[test]
fn lbrn_onto_an_empty_page_keeps_its_settings() {
    let mut d = Document::default();
    d.import_bytes("lbrn2", lb(&cut("Cut", 0, "C00", 90.0, 8.0, ""), &rect(0, 5.0, "")).as_bytes()).unwrap();
    d.add_page(false);
    d.import_bytes("lbrn2", lb(&cut("Cut", 0, "C00", 15.0, 200.0, ""), &rect(0, 5.0, "")).as_bytes()).unwrap();
    assert_eq!((of(&d, 0).speed, of(&d, 0).power), (200.0, 15.0));
}

#[test]
fn lbrn_no_runblower_tag_means_air_on() {
    let (d, note) = opened("lbrn2", &lb(&cut("Scan", 1, "C01", 86.7, 1000.0, ""), &rect(1, 5.0, "")));
    assert!(of(&d, 0).air, "air assist came in off; note: {note}");
}

#[test]
fn lbrn_no_minpower_tag_means_20_percent() {
    let (d, _) = opened("lbrn2", &lb(&cut("Cut", 1, "C01", 86.7, 1000.0, ""), &rect(1, 5.0, "")));
    assert_eq!(of(&d, 0).power_min, 20.0, "0 = as the power: 86.7 % in the corners instead of 20 %");
}

#[test]
fn lbrn_what_is_left_out_is_said() {
    // each of these changes what burns; every one the import leaves out without a word is listed
    let sub = "<SubLayer type=\"Scan\" index=\"1\"><maxPower Value=\"30\"/><speed Value=\"300\"/></SubLayer>";
    let cases = [
        ("sub-layer", sub, ""),
        ("kerf", "<kerf Value=\"0.15\"/>", ""),
        ("negative image", "<negative Value=\"1\"/>", ""),
        ("tabs", "<tabsEnabled Value=\"1\"/><tabCount Value=\"4\"/><tabSize Value=\"0.5\"/>", ""),
        ("Z offset", "<zOffset Value=\"-2\"/>", ""),
        ("pulse frequency", "<frequency Value=\"60000\"/>", ""),
        ("power scale", "", " PowerScale=\"40\""),
        ("locked", "", " Locked=\"1\""),
    ];
    let (_, plain_note) = opened("lbrn2", &lb(&cut("Cut", 1, "C01", 50.0, 20.0, ""), &rect(1, 5.0, "")));
    let plain = opened("lbrn2", &lb(&cut("Cut", 1, "C01", 50.0, 20.0, ""), &rect(1, 5.0, ""))).0;
    let silent: Vec<&str> = cases
        .iter()
        .filter(|(_, set, attr)| {
            let (d, note) = opened("lbrn2", &lb(&cut("Cut", 1, "C01", 50.0, 20.0, set), &rect(1, 5.0, attr)));
            d == plain && note == plain_note
        })
        .map(|c| c.0)
        .collect();
    assert!(silent.is_empty(), "dropped without a word: {silent:?} (note: {plain_note:?})");
}

#[test]
fn lbrn_a_sub_layers_passes_are_not_the_main_layers() {
    let sub = "<SubLayer type=\"Scan\" index=\"1\"><maxPower Value=\"30\"/><numPasses Value=\"5\"/></SubLayer>";
    let (d, _) = opened("lbrn2", &lb(&cut("Cut", 1, "C01", 50.0, 20.0, sub), &rect(1, 5.0, "")));
    assert_eq!(of(&d, 0).passes, 1);
}

#[test]
fn lbrn_a_tool_layer_does_not_burn() {
    // T1 / T2 (index 30 / 31): guides, never sent to the laser
    let set = "<CutSetting type=\"Tool\"><index Value=\"30\"/><name Value=\"T1\"/><priority Value=\"1\"/></CutSetting>";
    let (d, note) = opened("lbrn2", &lb(&(cut("Cut", 1, "C01", 50.0, 20.0, "") + set), &(rect(1, 5.0, "") + &rect(30, 40.0, ""))));
    let l = of(&d, 1);
    assert!(!l.output, "{} burns: {:?} {} mm/s {} %; note: {note}", l.name, l.mode, l.speed, l.power);
}

#[test]
fn lbrn_a_picture_that_does_not_read_is_said() {
    let set = "<CutSetting_Img type=\"Image\"><index Value=\"2\"/><name Value=\"C02\"/><maxPower Value=\"20\"/><speed Value=\"100\"/></CutSetting_Img>".to_string() + &cut("Cut", 0, "C00", 50.0, 20.0, "");
    // a TIFF (little-endian header): GBurn's decoder has none
    let tiff = "SUkqAAgAAAAAAAAAAAAAAAAAAAA=";
    let pic = format!("<Shape Type=\"Bitmap\" CutIndex=\"2\" W=\"40\" H=\"20\" File=\"a.tif\" Data=\"{tiff}\"><XForm>1 0 0 1 60 50</XForm></Shape>");
    let mut d = Document::default();
    let (n, note) = d.import_bytes("lbrn2", lb(&set, &(rect(0, 5.0, "") + &pic)).as_bytes()).unwrap();
    assert!(n == d.shapes.len() && (d.shapes.len() == 2 || note.contains("skipped")), "said {n} shapes, {} came in; note: {note}", d.shapes.len());
}

#[test]
fn lbrn_a_name_with_an_ampersand_reads_back() {
    let mut d = Document::default();
    d.layers[0].name = "Cut & score".into();
    d.add(make_rect(0.0, 0.0, 10.0, 10.0), 0);
    let (e, _) = opened("lbrn2", &d.export_lbrn2());
    assert_eq!(of(&e, 0).name, "Cut & score");
}

#[test]
fn lbrn_export_and_back_keeps_two_layers_named_cut() {
    // layers 3 and 4 of a design are both called "Cut" out of the box (`default_layer`)
    let mut d = with((0..4).map(default_layer).collect());
    (d.layers[2].speed, d.layers[3].speed) = (15.0, 99.0);
    d.add(make_rect(0.0, 0.0, 10.0, 10.0), 2);
    d.add(make_rect(20.0, 0.0, 30.0, 10.0), 3);
    let (e, _) = opened("lbrn2", &d.export_lbrn2());
    assert_eq!([of(&e, 0).speed, of(&e, 1).speed], [15.0, 99.0]);
}

#[test]
fn a_warp_past_its_horizon_saves_a_file_that_opens() {
    // the two top handles dragged past each other
    let mut d = Document::default();
    let id = d.add(make_rect(0.0, 0.0, 10.0, 10.0), 0);
    d.warp_quad(&[id], [pt(0.0, 0.0), pt(10.0, 0.0), pt(0.0, 10.0), pt(10.0, 10.0)]);
    let back = Document::from_json(&d.to_json());
    assert_eq!(back.map(|b| b.shapes.len()), Ok(1));
}

#[test]
fn clb_power_is_maxpower_not_maxpower2() {
    // LightBurn writes maxPower2 (the second laser, 20) right after maxPower, in every CutSetting it saves
    let x = format!("<LightBurnLibrary><Material name=\"Ply\"><Entry Thickness=\"3\" Desc=\"cut\" NoThickTitle=\"\">{}</Entry></Material></LightBurnLibrary>", cut("Cut", 0, "", 86.7, 12.0, ""));
    assert_eq!(gburn_core::text::parse_clb(&x)[0].power, 86.7);
}

/// one made-up project with everything at once: each layer as LightBurn would burn it, and a word on all the rest
#[test]
fn lbrn_a_whole_project_comes_in_layer_by_layer() {
    let sets = [
        "<CutSetting type=\"Scan\"><index Value=\"0\"/><name Value=\"Photo &amp; frame\"/><maxPower Value=\"30\"/><maxPower2 Value=\"20\"/><speed Value=\"400\"/><interval Value=\"0.08\"/><priority Value=\"0\"/><tabCount Value=\"1\"/><tabSize Value=\"0.5\"/></CutSetting>",
        "<CutSetting type=\"Cut\"><index Value=\"1\"/><name Value=\"Cut\"/><minPower Value=\"60\"/><maxPower Value=\"60\"/><speed Value=\"9\"/><numPasses Value=\"2\"/><kerf Value=\"0.1\"/><runBlower Value=\"0\"/><priority Value=\"2\"/><SubLayer type=\"Scan\" index=\"1\"><maxPower Value=\"5\"/><numPasses Value=\"9\"/></SubLayer></CutSetting>",
        "<CutSetting type=\"Cut\"><index Value=\"2\"/><name Value=\"Cut\"/><maxPower Value=\"15\"/><speed Value=\"120\"/><priority Value=\"1\"/><somethingNew Value=\"7\"/></CutSetting>",
        "<CutSetting type=\"Cut\"><index Value=\"3\"/><name Value=\"Off\"/><maxPower Value=\"80\"/><speed Value=\"10\"/><doOutput Value=\"0\"/><hide Value=\"1\"/><priority Value=\"3\"/></CutSetting>",
    ];
    let f = lb(&sets.concat(), &(0..4).map(|k| rect(k, 5.0 + 20.0 * k as f64, "")).collect::<String>());
    for used in [false, true] {
        let mut d = Document::default();
        if used {
            d.add(make_rect(0.0, 0.0, 5.0, 5.0), 0); // onto a design that has layers of these names
            d.layers[0].name = "Cut".into();
        }
        let was = d.clone();
        let (n, note) = d.import_bytes("lbrn2", f.as_bytes()).unwrap();
        assert_eq!(n, 4);
        let new = &d.layers[d.layers.len() - 4..];
        let is: Vec<_> = new.iter().map(|l| (l.mode, l.speed, l.power, l.power_min, l.passes, l.air, l.output, l.visible)).collect();
        assert_eq!(
            is,
            [
                (Mode::Fill, 400.0, 30.0, 20.0, 1, true, true, true),
                (Mode::Line, 120.0, 15.0, 0.0, 1, true, true, true), // 20 % at least, but never above its power
                (Mode::Line, 9.0, 60.0, 0.0, 2, false, false, true), // its sub-layer is missing: off until looked at
                (Mode::Line, 10.0, 80.0, 20.0, 1, true, false, false)
            ],
            "{note}"
        );
        assert_eq!(new.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), if used { ["Photo & frame", "Cut (2)", "Cut (3)", "Off"] } else { ["Photo & frame", "Cut", "Cut (2)", "Off"] });
        assert_eq!(&d.layers[..d.layers.len() - 4], if used { &was.layers[..] } else { &[] });
        // each shape on its own setting's layer
        let at: Vec<f64> = d.shapes[d.shapes.len() - 4..].iter().map(|s| d.layers[s.layer].speed).collect();
        assert_eq!(at, [400.0, 9.0, 120.0, 10.0]);
        let lines: Vec<&str> = note.lines().skip(1).collect();
        assert!(lines[0].ends_with("\t") && lines[1].ends_with("\tsomethingNew 7") && lines[2].ends_with("\t1 sub-layer, kerf 0.1\toff") && lines[3].ends_with("\t"), "{lines:?}");
    }
}

/// what would burn differently comes in switched off; what only fits worse, or was off anyway, stays as it was
#[test]
fn lbrn_a_layer_that_would_burn_wrongly_comes_in_off() {
    for (set, attr, off) in [
        ("<negative Value=\"1\"/>", "", true),
        ("<zOffset Value=\"-2\"/>", "", true),
        ("<zPerPass Value=\"0.5\"/>", "", true),
        ("", " PowerScale=\"40\"", true),
        ("", " PowerScale=\"100\"", false),
        ("<zOffset Value=\"0\"/><negative Value=\"0\"/>", "", false),
        ("<kerf Value=\"0.15\"/>", "", false),
        ("<tabsEnabled Value=\"1\"/><tabCount Value=\"4\"/>", "", false),
    ] {
        let two = cut("Cut", 1, "A", 50.0, 20.0, set) + &cut("Cut", 2, "B", 50.0, 20.0, "");
        let (d, note) = opened("lbrn2", &lb(&two, &(rect(1, 5.0, attr) + &rect(2, 30.0, ""))));
        assert_eq!((of(&d, 0).output, of(&d, 1).output, note.contains("\toff")), (!off, true, off), "{set}{attr}: {note}");
    }
}
