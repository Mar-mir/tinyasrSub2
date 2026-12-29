//! Model integration test. Needs the English and Persian packs.
//! Run with: TINYASRSUB_MODELS_DIR=path/to/packs cargo test --test model -- --ignored

use std::collections::HashMap;
use tinyasrsub::engine::{translate_cue, Engine};
use tinyasrsub::langpack::PackStore;
use tinyasrsub::settings::Tone;
use tinyasrsub::subtitle::Format;
use tinyasrsub::textprep::has_persian;

#[test]
#[ignore]
fn english_to_persian_informal_and_formal() {
    let mut eng = Engine::new(PackStore::default_locations());
    let tr = eng.translator("en").expect("packs present");
    let mut memo = HashMap::new();
    let mut out = Vec::new();
    for tone in [Tone::Informal, Tone::Formal] {
        let opt = tinytranslate::TranslateOptions {
            ctrl_mask: tone.ctrl_mask(),
            ..Default::default()
        };
        let o = translate_cue(
            tr,
            "Hey, are you coming tonight?",
            Format::Srt,
            opt,
            &mut memo,
        )
        .unwrap();
        println!("{tone:?}: {o}");
        assert!(!o.trim().is_empty());
        assert!(has_persian(&o));
        out.push(o);
    }
    assert_ne!(out[0], out[1], "tone should change the output");
}
