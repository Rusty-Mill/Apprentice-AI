//! Talk: live and replay CLI for the `Person` harness and stateless local
//! frozen-LLM verbal translator boundary (card #1735, docs/talk, D129, D146,
//! D239, D240, D258, D259). Off by default; zero learning-rule changes.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use apprentice::agent::Agent;
use apprentice::dials::Dials;
use apprentice::talk::{
    DEADLINE, LexicalTranslator, LivePerson, LocalLlmTranslator, TalkSession, Translator,
    WordTable, normalize_words, replay_session,
};

const USAGE: &str = "\
usage: talk [--tasks] [--seed N] [--steps N] [--llm-cmd CMD] [--template T] [--dials FILE] [--out DIR]
       talk --replay FILE
       talk --stub-llm [good|hallucinate|slow|overlong|closed|envcheck]

Live mode (default --seed 101, spent): reads lines from stdin through a
stateless local Translator + harness WordTable into caregiver Voice(0), drives
E3Mind (Learner behind companion_table + Net, foveal Concepts, Words, live E1
in-view orienting, and live E3 remembered-food map navigation, D275), and
writes DIR/transcript.jsonl (default runs/talk). Commands: plain text
(shared-attention gaze), :at DX DY <text>, :here <text>, :step [N], :feed,
:soothe, :dial <name> <val>, :world <seed>, :ask, :say, :quit.

Replay mode (--replay FILE): rebuilds Sim, E3Mind, Net, Concepts, and Words
from FILE's authoritative outside-input records with no Translator attached
(Q90, D258, D259, D275).";

#[derive(Debug, PartialEq)]
enum Mode {
    Live {
        tasks: bool,
        seed: u64,
        steps: usize,
        llm_cmd: Option<Vec<String>>,
        template: String,
        dials_file: Option<PathBuf>,
        out: PathBuf,
    },
    Replay {
        file: PathBuf,
    },
    StubLlm {
        behavior: String,
    },
}

fn split_cmd(s: &str) -> Result<Vec<String>, String> {
    let parts: Vec<String> = s.split_whitespace().map(str::to_string).collect();
    if parts.is_empty() {
        Err("--llm-cmd cannot be empty".into())
    } else {
        Ok(parts)
    }
}

fn parse(args: &[String]) -> Result<Mode, String> {
    if let Some(first) = args.first()
        && first == "--stub-llm"
    {
        if args.len() > 2 {
            return Err("--stub-llm accepts at most one behavior name".into());
        }
        let behavior = args.get(1).cloned().unwrap_or_else(|| "good".into());
        return Ok(Mode::StubLlm { behavior });
    }

    let mut seed: Option<u64> = None;
    let mut steps: Option<usize> = None;
    let mut llm_cmd: Option<Vec<String>> = None;
    let mut template: Option<String> = None;
    let mut dials_file: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut replay: Option<PathBuf> = None;

    let mut tasks = false;
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        if flag == "--tasks" {
            tasks = true;
            continue;
        }
        let value = it.next().ok_or_else(|| format!("{flag} needs a value"))?;
        let bad = || format!("bad value for {flag}: {value}");
        match flag.as_str() {
            "--seed" => seed = Some(value.parse().map_err(|_| bad())?),
            "--steps" => steps = Some(value.parse().map_err(|_| bad())?),
            "--llm-cmd" => llm_cmd = Some(split_cmd(value)?),
            "--template" => template = Some(value.clone()),
            "--dials" => dials_file = Some(PathBuf::from(value)),
            "--out" => out = Some(PathBuf::from(value)),
            "--replay" => replay = Some(PathBuf::from(value)),
            _ => return Err(format!("unknown flag: {flag}")),
        }
    }

    if let Some(file) = replay {
        if tasks
            || seed.is_some()
            || steps.is_some()
            || llm_cmd.is_some()
            || template.is_some()
            || dials_file.is_some()
            || out.is_some()
        {
            return Err("--replay accepts no other flags".into());
        }
        return Ok(Mode::Replay { file });
    }

    let max_steps = steps.unwrap_or(10_000);
    if max_steps == 0 {
        return Err("--steps must be at least 1".into());
    }
    let tmpl = template.unwrap_or_else(|| "there is {word}".into());
    if !tmpl.contains("{word}") {
        return Err("--template must contain `{word}`".into());
    }

    Ok(Mode::Live {
        tasks,
        seed: seed.unwrap_or(101),
        steps: max_steps,
        llm_cmd,
        template: tmpl,
        dials_file,
        out: out.unwrap_or_else(|| PathBuf::from("runs/talk")),
    })
}

fn run_stub_llm(behavior: &str) -> Result<(), String> {
    match behavior {
        "closed" => return Ok(()),
        "good" | "alt" | "hallucinate" | "slow" | "overlong" | "envcheck" => {}
        other => return Err(format!("unknown --stub-llm behavior: {other}")),
    }

    let lex = if behavior == "alt" {
        LexicalTranslator::with_template("it is {word}")
    } else {
        LexicalTranslator::new()
    };

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        if behavior == "slow" {
            thread::sleep(Duration::from_secs(5));
        }
        if behavior == "overlong" {
            let huge = "a".repeat(70_000);
            writeln!(stdout, "{huge}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
            continue;
        }
        let val: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
        if let Some(text) = val.get("extract").and_then(|v| v.as_str()) {
            let words = if behavior == "hallucinate" {
                let mut ws = lex.extract_words(text).map_err(|e| e.to_string())?;
                ws.push("banana".into());
                ws
            } else if behavior == "envcheck" {
                let scrubbed = std::env::var_os("CARGO_MANIFEST_DIR").is_none()
                    && std::env::var("HF_HUB_OFFLINE").as_deref() == Ok("1")
                    && std::env::var("TRANSFORMERS_OFFLINE").as_deref() == Ok("1")
                    && std::env::var("LLAMA_OFFLINE").as_deref() == Ok("1");
                if scrubbed {
                    normalize_words(text)
                        .into_iter()
                        .filter(|w| !apprentice::talk::is_closed_class(w))
                        .collect()
                } else {
                    vec!["envleak".into()]
                }
            } else {
                lex.extract_words(text).map_err(|e| e.to_string())?
            };
            let reply = serde_json::json!({ "words": words });
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        } else if let Some(tok) = val.get("render").and_then(|v| v.as_str()) {
            let phrased = if behavior == "hallucinate" {
                format!("eat tasty {tok}")
            } else {
                lex.render_word(tok).map_err(|e| e.to_string())?
            };
            let reply = serde_json::json!({ "text": phrased });
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        } else {
            return Err("expected `extract` or `render` key".into());
        }
    }
    Ok(())
}

fn execute(mode: Mode) -> Result<(), String> {
    match mode {
        Mode::StubLlm { behavior } => run_stub_llm(&behavior),
        Mode::Replay { file } => {
            let session = replay_session(&file).map_err(|e| e.to_string())?;
            println!(
                "replayed {:?}: seed {}  steps {}  concepts {}  heard_words {}  energy {}  place {:?}",
                file,
                session.seed(),
                session.step(),
                session.concepts().list().len(),
                session.words().heard_order().len(),
                session.sim().energy(),
                session.learner().place(),
            );
            Ok(())
        }
        Mode::Live {
            tasks,
            seed,
            steps,
            llm_cmd,
            template,
            dials_file,
            out,
        } => {
            let dials = match dials_file {
                Some(path) => {
                    let raw = fs::read_to_string(&path).map_err(|e| format!("{path:?}: {e}"))?;
                    serde_json::from_str::<Dials>(&raw).map_err(|e| format!("{path:?}: {e}"))?
                }
                None => Dials::default(),
            };
            let translator_box: Box<dyn Translator> = match llm_cmd {
                Some(cmd) => {
                    Box::new(LocalLlmTranslator::launch(&cmd, DEADLINE).map_err(|e| e.to_string())?)
                }
                None => Box::new(LexicalTranslator::with_template(template)),
            };
            let mut table = WordTable::new();
            let mut session = TalkSession::with_full_settings(
                seed,
                seed,
                Default::default(),
                dials,
                apprentice::talk::TalkSettings {
                    e4: apprentice::talk::E4Config { enabled: tasks },
                    ..Default::default()
                },
            )
            .map_err(|e| e.to_string())?;
            let stdin = io::stdin();
            let ran = {
                let mut person = LivePerson::new(stdin.lock(), translator_box.as_ref(), &mut table);
                session
                    .run_steps(&mut person, steps)
                    .map_err(|e| e.to_string())?
            };
            for reply in session.ask_log() {
                match reply {
                    Some(phrased) => println!("apprentice: {phrased}"),
                    None => println!("apprentice: (silent)"),
                }
            }
            let transcript_path = out.join("transcript.jsonl");
            session
                .write_transcript(&transcript_path)
                .map_err(|e| e.to_string())?;
            println!(
                "seed {}  ran {} steps  concepts {}  heard_words {}  transcript {:?}",
                session.seed(),
                ran,
                session.concepts().list().len(),
                session.words().heard_order().len(),
                transcript_path,
            );
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match parse(&args).and_then(execute) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("talk: {e}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(list: &[&str]) -> Vec<String> {
        list.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn cli_parses_defaults_and_validates_flags() {
        assert_eq!(
            parse(&[]).unwrap(),
            Mode::Live {
                tasks: false,
                seed: 101,
                steps: 10_000,
                llm_cmd: None,
                template: "there is {word}".into(),
                dials_file: None,
                out: PathBuf::from("runs/talk"),
            }
        );
        assert_eq!(
            parse(&s(&["--replay", "runs/talk/transcript.jsonl"])).unwrap(),
            Mode::Replay {
                file: PathBuf::from("runs/talk/transcript.jsonl"),
            }
        );
        assert_eq!(
            parse(&s(&["--stub-llm", "slow"])).unwrap(),
            Mode::StubLlm {
                behavior: "slow".into()
            }
        );
        assert!(parse(&s(&["--replay", "a.jsonl", "--seed", "101"])).is_err());
        assert!(parse(&s(&["--steps", "0"])).is_err());
        assert!(parse(&s(&["--template", "no placeholder"])).is_err());
        assert!(parse(&s(&["--llm-cmd", "   "])).is_err());
    }
}
