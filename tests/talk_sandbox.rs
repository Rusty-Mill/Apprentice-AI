//! Cross-OS T5 subprocess sandboxing and D239 two-process swap tests for
//! `LocalLlmTranslator` (`card #1735`, `D258`, `D259`).
//!
//! Runs on both Ubuntu Linux and Windows using `CARGO_BIN_EXE_talk --stub-llm`
//! so real OS pipes, `env_clear()` + offline flags, deadlines, and line-length
//! caps are enforced identically across platforms.

use std::io::Cursor;
use std::time::{Duration, Instant};

use apprentice::dials::Dials;
use apprentice::e1::{Life as E1Life, inspect_with_translators};
use apprentice::e3::{Life as E3Life, inspect_with_translators as inspect_e3_with_translators};
use apprentice::talk::{
    DEADLINE, LivePerson, LocalLlmTranslator, TalkSession, TranslateError, WordTable, translate_in,
    translate_out,
};

fn stub_cmd(behavior: &str) -> Vec<String> {
    vec![
        env!("CARGO_BIN_EXE_talk").to_string(),
        "--stub-llm".to_string(),
        behavior.to_string(),
    ]
}

#[test]
fn t5_subprocess_pipe_extracts_renders_and_scrubs_parent_env_to_offline() {
    assert!(
        std::env::var_os("CARGO_MANIFEST_DIR").is_some(),
        "Cargo sets CARGO_MANIFEST_DIR in the parent test process"
    );
    let llm = LocalLlmTranslator::launch(&stub_cmd("envcheck"), DEADLINE).expect("launches");
    // `envcheck` emits `"envleak"` (tripping D146 AddedContent!) unless CARGO_MANIFEST_DIR
    // was scrubbed by `env_clear()` and HF_HUB_OFFLINE/TRANSFORMERS_OFFLINE/LLAMA_OFFLINE == "1".
    let words = translate_in(&llm, "Look at the food and wall!").expect("scrubbed & offline");
    assert_eq!(words, vec!["food".to_string(), "wall".to_string()]);
    assert_eq!(
        translate_out(&llm, "food").expect("renders"),
        "there is food"
    );
}

#[test]
fn t5_subprocess_hallucination_is_caught_by_fail_closed_harness_guard() {
    let llm = LocalLlmTranslator::launch(&stub_cmd("hallucinate"), DEADLINE).expect("launches");
    assert!(matches!(
        translate_in(&llm, "Look at the food!"),
        Err(TranslateError::AddedContent { .. })
    ));
    assert!(matches!(
        translate_out(&llm, "food"),
        Err(TranslateError::AddedContent { .. })
    ));
}

#[test]
fn t5_subprocess_deadline_overlong_line_and_closed_pipe_fail_closed() {
    let short = Duration::from_millis(200);
    let slow = LocalLlmTranslator::launch(&stub_cmd("slow"), short).expect("launches");
    let begun = Instant::now();
    let err = translate_in(&slow, "Look at the food!").expect_err("must time out");
    assert!(begun.elapsed() < Duration::from_secs(4));
    assert!(matches!(err, TranslateError::Timeout(d) if d == short));
    drop(slow);

    let overlong = LocalLlmTranslator::launch(&stub_cmd("overlong"), DEADLINE).expect("launches");
    let err = translate_in(&overlong, "Look at the food!").expect_err("too long");
    assert!(matches!(err, TranslateError::TooLong));

    let closed = LocalLlmTranslator::launch(&stub_cmd("closed"), DEADLINE).expect("launches");
    let err = translate_in(&closed, "Look at the food!").expect_err("closed");
    assert!(matches!(
        err,
        TranslateError::Closed | TranslateError::Write(_)
    ));
}

#[test]
fn t2_t5_two_separate_subprocess_translators_pass_d239_swap_and_replay() {
    // Teach through subprocess LLM A (`--stub-llm good` -> "there is {word}"),
    // then kill LLM A and query through subprocess LLM B (`--stub-llm alt` -> "it is {word}").
    let llm_a = LocalLlmTranslator::launch(&stub_cmd("good"), DEADLINE).expect("launch A");
    let mut table = WordTable::new();
    let mut session = TalkSession::new(101, Dials::default()).expect("session");

    let teach_script = "\
Look at the food!
That is a wall.
Watch the hazard!
Here is empty.
:step 20
:quit
";
    {
        let mut person = LivePerson::new(Cursor::new(teach_script.as_bytes()), &llm_a, &mut table);
        session.run_steps(&mut person, 100).expect("teach");
    }
    drop(llm_a);

    let llm_b = LocalLlmTranslator::launch(&stub_cmd("alt"), DEADLINE).expect("launch B");
    let food_toks = translate_in(&llm_b, "please find the food").expect("extract B");
    assert_eq!(food_toks, vec!["food".to_string()]);
    let food_w = table.lookup(&food_toks[0]).expect("interned by A");
    assert!(session.words().heard(food_w));
    assert_eq!(
        translate_out(&llm_b, table.token(food_w).unwrap()).expect("render B"),
        "it is food"
    );
}

#[test]
fn e1_d239_two_subprocess_llm_swap_and_zero_all_leak_hold() {
    let llm_a = LocalLlmTranslator::launch(&stub_cmd("good"), DEADLINE).expect("launch A");
    let llm_b = LocalLlmTranslator::launch(&stub_cmd("alt"), DEADLINE).expect("launch B");
    let life = E1Life {
        first: 600,
        new: 200,
        ..E1Life::PINNED
    };
    let report = inspect_with_translators(101, life, &llm_a, &llm_b).expect("subprocess swap E1");
    assert!(
        report.row.acc_swapped >= 0.85,
        "expected subprocess-swapped E1 accuracy >= 0.85, got {}",
        report.row.acc_swapped
    );
    assert!(report.row.swapped_leak_ok, "swapped zero_all leak failed");
    assert!(report.row.grounded, "D147 grounding failed");
}

#[test]
fn e3_d239_two_subprocess_llm_swap_and_zero_all_leak_hold() {
    let llm_a = LocalLlmTranslator::launch(&stub_cmd("good"), DEADLINE).expect("launch A");
    let llm_b = LocalLlmTranslator::launch(&stub_cmd("alt"), DEADLINE).expect("launch B");
    let life = E3Life {
        first: 900,
        new: 450,
        ..E3Life::PINNED
    };
    let report =
        inspect_e3_with_translators(101, life, &llm_a, &llm_b).expect("subprocess swap E3");
    assert!(
        report.row.probe_count > 0,
        "expected eligible out-of-view remembered-food snapshots on seed 101"
    );
    assert!(
        report.row.steps_swapped < report.row.steps_random,
        "expected subprocess-swapped E3 steps ({}) < random steps ({})",
        report.row.steps_swapped,
        report.row.steps_random
    );
    assert!(report.row.swapped_leak_ok, "swapped zero_all leak failed");
    assert!(report.row.grounded, "D147 + forget_maps grounding failed");
}
