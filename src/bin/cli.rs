//! Small command line front end. Used for the model spike, CI smoke tests
//! and the performance numbers in the test report.
//!
//! Usage:
//!   tinyasrsub-cli translate <input> [--out <file>] [--src en] [--tone informal|formal|auto|plural] [--fast] [--no-color]
//!   tinyasrsub-cli spike [--src en] "<sentence>"
//!   tinyasrsub-cli install <code>

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use tinyasrsub::engine::{self, Engine, JobEvent, JobRequest};
use tinyasrsub::langpack::{self, PackStore};
use tinyasrsub::settings::{Tone, DEFAULT_COLOR};

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn parse_tone(s: &str) -> Tone {
    match s {
        "formal" => Tone::Formal,
        "auto" => Tone::Auto,
        "plural" | "plural_you" => Tone::PluralYou,
        _ => Tone::Informal,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("");
    let store = PackStore::default_locations();
    let code = match cmd {
        "translate" => translate(&args, store),
        "spike" => spike(&args, store),
        "install" => install(&args, store),
        _ => {
            eprintln!("usage: tinyasrsub-cli translate|spike|install ...");
            2
        }
    };
    std::process::exit(code);
}

fn spike(args: &[String], store: PackStore) -> i32 {
    let src = arg_value(args, "--src").unwrap_or_else(|| "en".into());
    let text = args.last().cloned().unwrap_or_default();
    let mut eng = Engine::new(store);
    let t0 = Instant::now();
    let tr = match eng.translator(&src) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    println!("model load: {} ms", t0.elapsed().as_millis());
    for tone in [Tone::Informal, Tone::Formal] {
        let opt = tinytranslate::TranslateOptions {
            ctrl_mask: tone.ctrl_mask(),
            ..Default::default()
        };
        let mut memo = Default::default();
        let out =
            engine::translate_cue(tr, &text, tinyasrsub::subtitle::Format::Srt, opt, &mut memo)
                .unwrap_or_default();
        println!("{:?} (ctrl_mask {}): {}", tone, tone.ctrl_mask(), out);
        if !tinyasrsub::textprep::has_persian(&out) {
            eprintln!("output has no Persian script");
            return 1;
        }
    }
    0
}

fn translate(args: &[String], store: PackStore) -> i32 {
    let Some(input) = args.get(2).map(PathBuf::from) else {
        eprintln!("missing input");
        return 2;
    };
    let output = arg_value(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| tinyasrsub::output::output_path(&input, None));
    let tone = parse_tone(&arg_value(args, "--tone").unwrap_or_default());
    let req = JobRequest {
        input,
        output,
        source_lang: arg_value(args, "--src").unwrap_or_else(|| "en".into()),
        ctrl_mask: tone.ctrl_mask(),
        beam: if args.iter().any(|a| a == "--fast") {
            1
        } else {
            4
        },
        color: if args.iter().any(|a| a == "--no-color") {
            None
        } else {
            Some(DEFAULT_COLOR.into())
        },
        fallback_fps: 23.976,
    };
    let mut eng = Engine::new(store);
    let cancel = AtomicBool::new(false);
    let t0 = Instant::now();
    let mut load_start = None;
    let mut first_progress = None;
    let r = engine::run_job(&mut eng, &req, &cancel, |e| match e {
        JobEvent::Parsed { format, cues } => println!("format: {format}, cues: {cues}"),
        JobEvent::LoadingModel => load_start = Some(Instant::now()),
        JobEvent::Progress { done, total } => {
            if done == 0 {
                first_progress = Some(Instant::now());
                if let Some(l) = load_start {
                    println!("model load: {} ms", l.elapsed().as_millis());
                }
            }
            if total > 0 && (done % 100 == 0 || done == total) {
                eprintln!("{done}/{total}");
            }
        }
    });
    match r {
        Ok(rep) => {
            if let Some(f) = first_progress {
                println!("translation: {} ms", f.elapsed().as_millis());
            }
            println!("total: {} ms", t0.elapsed().as_millis());
            println!("output: {}", rep.output.display());
            if !rep.failed_cues.is_empty() {
                println!("failed cues kept original text: {:?}", rep.failed_cues);
            }
            for w in rep.warnings {
                println!("warning: {w:?}");
            }
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

fn install(args: &[String], store: PackStore) -> i32 {
    let Some(code) = args.get(2) else { return 2 };
    let cancel = AtomicBool::new(false);
    let s2 = store.clone();
    let r = store.install(
        code,
        &cancel,
        |p| {
            eprint!(
                "\r{}/{} {} / {} MiB   ",
                p.pack_index + 1,
                p.pack_count,
                langpack::mib(p.all_done),
                langpack::mib(p.all_total)
            )
        },
        |a, b| engine::validate_source_packs(&s2, a, b),
        &langpack::http_fetch,
    );
    eprintln!();
    match r {
        Ok(()) => {
            println!("installed {code}");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}
