use std::io::Write as _;

use super::*;

/// One skin property, as the stream writes it.
fn property(name: &str, value: &[u8]) -> Vec<u8> {
    let mut name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    name.extend([0, 0]);
    let mut out = u32::try_from(name.len()).unwrap().to_le_bytes().to_vec();
    out.extend(name);
    out.extend(u32::try_from(value.len()).unwrap().to_le_bytes());
    out.extend(value);
    out
}

/// One skin object: its name, its text colour and its ground, each written
/// blue first as a skin writes it.
fn object(name: &str, text: Rgb, back: Rgb) -> Vec<u8> {
    let units: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut named = u32::try_from(units.len()).unwrap().to_le_bytes().to_vec();
    named.extend(units);
    let mut style = vec![0_u8; 16];
    style[8..11].copy_from_slice(&[text[2], text[1], text[0]]);
    let mut ground = 4_u32.to_le_bytes().to_vec();
    ground.extend([back[2], back[1], back[0], 0]);
    let mut out = property("m_bstrName", &named);
    out.extend(property("m_bstrCaption", &[0, 0, 0, 0]));
    out.extend(property("m_TextStyle", &style));
    out.extend(property("m_BackColor", &ground));
    out
}

/// A compound file with `data` as its `SkinData`.
fn skin(data: &[u8]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
    file.create_stream("/SkinData")
        .unwrap()
        .write_all(data)
        .unwrap();
    file.flush().unwrap();
    file.into_inner().into_inner()
}

/// A skin like *stealth*: its presets, and, when `windows`, its windows'
/// own colours.
fn stealth(windows: bool) -> Vec<u8> {
    let mut data = vec![7, 7, 7];
    let mut objects = vec![
        ("presetBold", [0x80, 0xff, 0x80], [0, 0, 0]),
        ("presetSpeech", [0x80, 0xff, 0xff], [0, 0, 0]),
        ("presetWhisper", [0xe1, 0xe1, 0x00], [0, 0, 0]),
        ("presetLink", [0, 0, 0], [0xc8, 0x64, 0x32]),
        ("presetLinkUnderline", [0xc8, 0x64, 0x32], [0, 0, 0]),
        ("presetWatching", [0, 0, 0], [0, 0, 0]),
        ("presetCommand", [0, 0, 0], [0xff, 0xff, 0xff]),
        ("LeftPanel", [0, 0, 0], [0xff, 0xff, 0xff]),
    ];
    if windows {
        objects.extend([
            ("PanelBackground", [0xc8, 0x64, 0x32], [0, 0, 0]),
            ("Text", [0xc8, 0x64, 0x32], [0x30, 0x30, 0x30]),
            ("expand", [0xc0, 0xc0, 0xc0], [0, 0, 0]),
        ]);
    }
    for (name, text, back) in objects {
        data.extend(object(name, text, back));
    }
    skin(&data)
}

#[test]
fn a_skins_colours_are_read_by_their_names_red_last() {
    let read = read_skin(&stealth(true)).unwrap();
    let presets: Vec<(&str, &str)> = read
        .presets
        .iter()
        .map(|(id, colour)| (id.as_str(), colour.as_str()))
        .collect();
    assert_eq!(
        presets,
        [
            ("bold", "#80ff80"),
            ("link", "#c86432"),
            ("speech", "#80ffff"),
            ("whisper", "#e1e100"),
        ]
    );
    assert_eq!(read.notes.len(), 2, "{:?}", read.notes);
    assert!(read.notes[0].contains("watching"), "{:?}", read.notes);
    assert!(read.notes[1].contains("command"), "{:?}", read.notes);
    assert_eq!(
        read.background,
        Some([0, 0, 0]),
        "the panel's, the left one left alone"
    );
    assert_eq!(read.seed, Some([0xc8, 0x64, 0x32]));
    assert_eq!(read.text, Some([0xc0, 0xc0, 0xc0]));
    let bare = read_skin(&stealth(false)).unwrap();
    assert_eq!((bare.background, bare.text), (None, None));
    assert_eq!(bare.seed, Some([0xc8, 0x64, 0x32]), "its links'");
    assert!(read_skin(b"not a skin").is_err());
    assert_eq!(read_skin(&skin(b"")).unwrap(), Skin::default());
}

#[test]
fn a_settings_files_presets_are_read_through_its_palette() {
    let xml = "<settings>\n<palette><i id='6' color='#FF3300'/></palette>\n\
               <!-- <presets><p id='speech' color='#123456'/></presets> -->\n\
               <presets local=\"\"><p id='roomName' color='#ECC013' bgcolor='skin' line='y'/>\
               <p id='bold' color='@6'/><p id='speech' color='skin'/><p id='thought' color='@9'/>\
               <p id='familiar' color='#00FF00'/><p id='whisper' color='green'/></presets>\n</settings>";
    let (presets, notes) = settings_presets(xml);
    assert_eq!(presets.get("roomName").map(String::as_str), Some("#ecc013"));
    assert_eq!(presets.get("bold").map(String::as_str), Some("#ff3300"));
    assert!(!presets.contains_key("speech"), "the skin's");
    assert_eq!(notes.len(), 2, "{notes:?}");
    let (pins, notes) = pins_from_wrayth(&presets);
    assert_eq!(pins.get(&Token::RoomName), Some(&[0xec, 0xc0, 0x13]));
    assert_eq!(pins.get(&Token::Creature), Some(&[0xff, 0x33, 0x00]));
    assert_eq!(pins.len(), 2);
    assert!(notes[0].contains("familiar"), "{notes:?}");
}

#[test]
fn an_import_writes_a_theme_and_never_over_one_there() {
    let dir = std::env::temp_dir().join(format!("hydra-wrayth-import-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let folder = dir.join("themes");
    let file = dir.join("stealth.skn");
    std::fs::write(&file, stealth(true)).unwrap();
    let (name, said) = import(&folder, &file, None).unwrap();
    assert_eq!(name, "stealth");
    assert!(
        said.contains("5 colour(s)"),
        "the presets and the text: {said}"
    );
    assert!(said.contains("seed #c86432"), "{said}");
    assert!(said.contains("watching"), "the rest said: {said}");
    let themes = Themes::load(&folder);
    let theme = themes.get("stealth").expect("there");
    assert_eq!(theme.base, None, "generated round its own colours");
    assert_eq!(theme.recipe.background.as_deref(), Some("#000000"));
    let palette = themes.outfit("stealth").unwrap().palette;
    assert_eq!(palette.get(Token::Speech), [0x80, 0xff, 0xff]);
    assert_eq!(palette.get(Token::Link), [0xc8, 0x64, 0x32]);
    assert_eq!(palette.get(Token::Text), [0xc0, 0xc0, 0xc0]);
    assert_eq!(palette.get(Token::Canvas), [0, 0, 0]);
    assert!(import(&folder, &file, None).is_err(), "never written over");
    assert!(import(&folder, &file, Some("light")).is_err(), "built in");

    let bare = dir.join("bare.skn");
    std::fs::write(&bare, stealth(false)).unwrap();
    import(&folder, &bare, None).unwrap();
    let themes = Themes::load(&folder);
    assert_eq!(
        themes.get("bare").unwrap().base.as_deref(),
        Some(Theme::DEFAULT)
    );
    let palette = themes.outfit("bare").unwrap().palette;
    assert_eq!(
        palette.get(Token::Health),
        Token::Health.bare(),
        "Despana's"
    );

    let settings = dir.join("1147121.xml");
    std::fs::write(
        &settings,
        "<settings><presets><p id='speech' color='skin'/></presets></settings>",
    )
    .unwrap();
    assert!(
        import(&folder, &settings, None)
            .unwrap_err()
            .contains("the skin's")
    );
    assert!(import(&folder, &dir.join("missing.skn"), None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The five skins the author keeps, when they are there (not in CI), read
/// as the author sees them (2026-10-02): *stealth* burnt orange on black,
/// *stealthblue* blue, *storm* navy.
#[test]
#[ignore = "reads the author's skins"]
fn the_authors_skins_read() {
    let folder = Path::new(r"E:\Gemstone\dev\Wrayth Skins");
    for name in ["NishiFront21", "stealth", "stealthblue", "storm", "Brute"] {
        let bytes = std::fs::read(folder.join(format!("{name}.skn"))).unwrap();
        let read = read_skin(&bytes).unwrap();
        println!("{name}: {read:?}");
        assert!(read.presets.len() >= 6, "{name}: {read:?}");
        let seed = read.seed.map(hex);
        let background = read.background.map(hex);
        match name {
            "stealth" => {
                assert_eq!(seed.as_deref(), Some("#c86432"));
                assert_eq!(background.as_deref(), Some("#000000"));
            }
            "stealthblue" => assert_eq!(seed.as_deref(), Some("#0080ff")),
            "storm" => {
                assert_eq!(background.as_deref(), Some("#141e28"));
                assert_eq!(read.presets["speech"], "#80ffff");
            }
            _ => {}
        }
    }
}
