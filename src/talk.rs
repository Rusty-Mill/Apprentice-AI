//! Talk: `Person` inter-step harness, stateless local frozen-LLM verbal
//! translator boundary, harness-only `WordTable`, append-only JSONL transcript
//! with changed-only word-link deltas, and bit-for-bit session replay without
//! invoking any translator (card #1735, docs/talk, D129, D146, D239, D240,
//! D258, D259).
//!
//! Off by default and zero learning-rule changes (`D1`, `D30`, `D148` card 1):
//! `Apprentice`, `caregiver.rs`, `mentor.rs`, `plug.rs`, `Table::today()`, and
//! every golden hash stay untouched and byte-identical.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::agent::Agent;
use crate::apprentice::Mind;
use crate::body::{Action, Needs, Observation, Said, Word};
use crate::caregiver::{
    BUMP, DISCOMFORT_KEEP, DISTRESS_KEEP, DISTRESS_RISE, FEED, HURT, Remedy, hunger,
};
use crate::concepts::{self, Concepts, FIRST_STEPS, NEW_STEPS};
use crate::dials::{BadValue, Change, Dial, Dials};
use crate::e1::{self, companion_table};
use crate::e2;
use crate::e3::{self, E3Mind};
use crate::gaze::{self, TEACHER_VOICE, foveated_input, gaze_index};
use crate::life::{Learner, Setting};
use crate::network::Net;
use crate::rng::Rng;
use crate::sim::{Config, Event, Outcome, Sim, SimError};
use crate::words::{self, CAT_EMPTY, CAT_FOOD, CAT_HAZARD, CAT_WALL, CATEGORIES, WORDS, Words};
use crate::world::{Cell, Pos};

/// Maximum JSONL line length from a local frozen-LLM subprocess (`src/plug.rs`).
pub const MAX_LINE: usize = 64 * 1024;

/// Default per-call deadline on a local frozen-LLM subprocess (`src/plug.rs`).
pub const DEADLINE: Duration = Duration::from_secs(10);

/// Transcript schema version (`D258`, `D259`).
pub const TRANSCRIPT_VERSION: u32 = 1;

const PERSON_VOCAB_SALT: u64 = 0x7461_6c6b_5f76_6f63;
const PERSON_SALT: u64 = 0x7461_6c6b_5f70_6572;
const RANDOM_PERSON_SALT: u64 = 0x7461_6c6b_5f72_6e64;

/// Closed-class English function and framing words allowed around a single
/// content word on `Translator` input/output (`D146`, `D258`, `D259`).
pub const CLOSED_CLASS: &[&str] = &[
    "a", "about", "an", "and", "are", "around", "at", "away", "be", "by", "can", "come", "do",
    "find", "for", "from", "get", "go", "here", "i", "in", "into", "is", "it", "its", "look", "me",
    "my", "near", "no", "not", "now", "of", "on", "one", "or", "out", "over", "please", "see",
    "show", "so", "some", "step", "take", "that", "the", "there", "these", "this", "those", "to",
    "toward", "towards", "up", "walk", "watch", "we", "what", "where", "which", "with", "you",
    "your",
];

/// Whether `word` (already lowercase ASCII) is in [`CLOSED_CLASS`].
pub fn is_closed_class(word: &str) -> bool {
    CLOSED_CLASS.binary_search(&word).is_ok()
}

/// Lowercases and splits `text` into non-empty ASCII alphanumeric word tokens.
pub fn normalize_words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

/// Errors from the stateless verbal [`Translator`] boundary (`D258`, `D259`).
#[derive(Debug)]
pub enum TranslateError {
    Launch(io::Error),
    Write(io::Error),
    Read(io::Error),
    Closed,
    Timeout(Duration),
    TooLong,
    BadReply {
        line: String,
        why: String,
    },
    /// `D146` hard guard: translator added ungrounded content words or omitted the requested token.
    AddedContent {
        detail: String,
    },
}

impl fmt::Display for TranslateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Launch(e) => write!(f, "could not launch local translator: {e}"),
            Self::Write(e) => write!(f, "could not write to local translator: {e}"),
            Self::Read(e) => write!(f, "could not read from local translator: {e}"),
            Self::Closed => write!(f, "local translator closed its output"),
            Self::Timeout(d) => write!(f, "local translator timed out after {d:?}"),
            Self::TooLong => write!(f, "local translator reply exceeded {MAX_LINE} bytes"),
            Self::BadReply { line, why } => write!(f, "bad translator reply {line:?}: {why}"),
            Self::AddedContent { detail } => write!(f, "translator violated D146 guard: {detail}"),
        }
    }
}

impl std::error::Error for TranslateError {}

/// Errors from [`TalkSession`], [`Person`], [`WordTable`], or [`replay_session`].
#[derive(Debug)]
pub enum TalkError {
    Sim(SimError),
    Concepts(concepts::Error),
    Dial(BadValue),
    Translate(TranslateError),
    Io(io::Error),
    Json(serde_json::Error),
    /// More than 256 distinct content words in one life (`Word(u8)` ceiling, `D146`).
    VocabularyFull,
    Command(String),
    Transcript(String),
}

impl fmt::Display for TalkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sim(e) => write!(f, "{e}"),
            Self::Concepts(e) => write!(f, "{e}"),
            Self::Dial(e) => write!(f, "{e}"),
            Self::Translate(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::Json(e) => write!(f, "{e}"),
            Self::VocabularyFull => write!(f, "word table full (256 Word(u8) slots, D146)"),
            Self::Command(s) => write!(f, "bad talk command: {s}"),
            Self::Transcript(s) => write!(f, "bad transcript: {s}"),
        }
    }
}

impl std::error::Error for TalkError {}

impl From<SimError> for TalkError {
    fn from(e: SimError) -> Self {
        Self::Sim(e)
    }
}

impl From<concepts::Error> for TalkError {
    fn from(e: concepts::Error) -> Self {
        Self::Concepts(e)
    }
}

impl From<BadValue> for TalkError {
    fn from(e: BadValue) -> Self {
        Self::Dial(e)
    }
}

impl From<TranslateError> for TalkError {
    fn from(e: TranslateError) -> Self {
        Self::Translate(e)
    }
}

impl From<io::Error> for TalkError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for TalkError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// Strictly stateless verbal translator across the discrete word boundary
/// (`D129`, `D146`, `D239`, `D258`, `D259`).
///
/// Implementations take `&self` and single utterances/tokens only: zero
/// conversation history, zero notes files, zero world/concept state, and zero
/// embeddings ever cross.
pub trait Translator {
    /// Extracts normalized lowercase content-word tokens from one utterance.
    fn extract_words(&self, text: &str) -> Result<Vec<String>, TranslateError>;

    /// Phrases one chosen content-word token using only `token` + [`CLOSED_CLASS`].
    fn render_word(&self, token: &str) -> Result<String, TranslateError>;
}

fn token_grounded_in_surface(tok: &str, surface: &[String]) -> bool {
    if tok.is_empty() || !tok.chars().all(|c| c.is_ascii_alphanumeric()) {
        return false;
    }
    surface.iter().any(|s| {
        s == tok
            || s.strip_suffix('s') == Some(tok)
            || s.strip_suffix("es") == Some(tok)
            || tok.strip_suffix('s') == Some(s.as_str())
    })
}

/// Runs `translator.extract_words(text)` behind the fail-closed `D146` input
/// no-added-content guard (`D258`, `D259`).
pub fn translate_in(
    translator: &dyn Translator,
    text: &str,
) -> Result<Vec<String>, TranslateError> {
    let surface = normalize_words(text);
    let raw = translator.extract_words(text)?;
    let mut out = Vec::with_capacity(raw.len());
    for item in raw {
        let tok = item.trim().to_ascii_lowercase();
        if !token_grounded_in_surface(&tok, &surface) {
            return Err(TranslateError::AddedContent {
                detail: format!("extracted token {tok:?} not grounded in utterance {text:?}"),
            });
        }
        if is_closed_class(&tok) {
            return Err(TranslateError::AddedContent {
                detail: format!("closed-class word {tok:?} emitted as content token"),
            });
        }
        out.push(tok);
    }
    Ok(out)
}

/// Runs `translator.render_word(token)` behind the fail-closed `D146` output
/// no-added-content guard (`D258`, `D259`).
pub fn translate_out(translator: &dyn Translator, token: &str) -> Result<String, TranslateError> {
    let norm = token.trim().to_ascii_lowercase();
    if norm.is_empty() || !norm.chars().all(|c| c.is_ascii_alphanumeric()) || is_closed_class(&norm)
    {
        return Err(TranslateError::AddedContent {
            detail: format!("invalid content token {token:?} requested for rendering"),
        });
    }
    let rendered = translator.render_word(&norm)?;
    let words = normalize_words(&rendered);
    let mut saw_target = false;
    for w in &words {
        if w == &norm {
            saw_target = true;
        } else if !is_closed_class(w) {
            return Err(TranslateError::AddedContent {
                detail: format!(
                    "rendered phrase {rendered:?} injected unrequested content word {w:?} (expected only {norm:?} + closed-class)"
                ),
            });
        }
    }
    if !saw_target {
        return Err(TranslateError::AddedContent {
            detail: format!("rendered phrase {rendered:?} omitted target token {norm:?}"),
        });
    }
    Ok(rendered)
}

/// Deterministic zero-weight in-process [`Translator`] (`D258`, `D259`).
///
/// Strips [`CLOSED_CLASS`] function/framing words on input and renders a chosen
/// content token through a function-word template containing `{word}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexicalTranslator {
    template: String,
}

impl Default for LexicalTranslator {
    fn default() -> Self {
        Self::new()
    }
}

impl LexicalTranslator {
    pub fn new() -> Self {
        Self {
            template: "there is {word}".to_string(),
        }
    }

    pub fn with_template(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
        }
    }
}

impl Translator for LexicalTranslator {
    fn extract_words(&self, text: &str) -> Result<Vec<String>, TranslateError> {
        Ok(normalize_words(text)
            .into_iter()
            .filter(|w| !is_closed_class(w))
            .collect())
    }

    fn render_word(&self, token: &str) -> Result<String, TranslateError> {
        Ok(self.template.replace("{word}", token))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum LlmRequest<'a> {
    Extract(&'a str),
    Render(&'a str),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractReply {
    words: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenderReply {
    text: String,
}

/// Local frozen-LLM subprocess [`Translator`] over a bounded stdin/stdout JSONL
/// pipe reusing `src/plug.rs`'s sandbox discipline (`D129`, `D239`, `D258`, `D259`).
///
/// Interior pipe synchronization uses `Mutex` so [`Translator`]'s `&self`
/// contract stays strictly stateless to callers while each request sends a
/// single independent JSON line and waits at most `deadline`.
pub struct LocalLlmTranslator {
    inner: std::sync::Mutex<LlmPipe>,
}

struct LlmPipe {
    child: Child,
    to_llm: Sender<Vec<u8>>,
    written: Receiver<io::Result<()>>,
    replies: Receiver<Result<String, TranslateError>>,
    deadline: Duration,
}

impl LocalLlmTranslator {
    /// Launches local command `cmd` (program, then arguments) in a scrubbed
    /// offline environment (`env_clear()` keeping only minimal OS lookup vars
    /// plus `HF_HUB_OFFLINE=1`, `TRANSFORMERS_OFFLINE=1`, `LLAMA_OFFLINE=1`).
    pub fn launch(cmd: &[String], deadline: Duration) -> Result<Self, TranslateError> {
        let (program, args) = cmd.split_first().ok_or_else(|| {
            TranslateError::Launch(io::Error::new(
                io::ErrorKind::InvalidInput,
                "empty translator command",
            ))
        })?;
        let mut command = Command::new(program);
        command.env_clear();
        for key in ["PATH", "SystemRoot", "SYSTEMROOT", "COMSPEC", "PATHEXT"] {
            if let Some(val) = std::env::var_os(key) {
                command.env(key, val);
            }
        }
        command
            .env("HF_HUB_OFFLINE", "1")
            .env("TRANSFORMERS_OFFLINE", "1")
            .env("LLAMA_OFFLINE", "1");

        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(TranslateError::Launch)?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(TranslateError::Launch(io::Error::other(
                "no pipe to local translator",
            )));
        };
        let (to_llm, lines) = mpsc::channel();
        let (acks, written) = mpsc::channel();
        let (replied, replies) = mpsc::channel();
        thread::spawn(move || write_pipe(stdin, lines, acks));
        thread::spawn(move || read_pipe(BufReader::new(stdout), replied));
        Ok(Self {
            inner: std::sync::Mutex::new(LlmPipe {
                child,
                to_llm,
                written,
                replies,
                deadline,
            }),
        })
    }

    fn call(&self, req: &LlmRequest<'_>) -> Result<String, TranslateError> {
        let pipe = self
            .inner
            .lock()
            .map_err(|_| TranslateError::Write(io::Error::other("poisoned translator mutex")))?;
        let mut line = serde_json::to_vec(req).map_err(|e| TranslateError::Write(e.into()))?;
        line.push(b'\n');
        let gone = || TranslateError::Write(io::ErrorKind::BrokenPipe.into());
        pipe.to_llm.send(line).map_err(|_| gone())?;
        match pipe.written.recv_timeout(pipe.deadline) {
            Ok(done) => done.map_err(TranslateError::Write)?,
            Err(RecvTimeoutError::Timeout) => return Err(TranslateError::Timeout(pipe.deadline)),
            Err(RecvTimeoutError::Disconnected) => return Err(gone()),
        }
        match pipe.replies.recv_timeout(pipe.deadline) {
            Ok(reply) => reply,
            Err(RecvTimeoutError::Timeout) => Err(TranslateError::Timeout(pipe.deadline)),
            Err(RecvTimeoutError::Disconnected) => Err(TranslateError::Closed),
        }
    }
}

fn write_pipe(mut stdin: ChildStdin, lines: Receiver<Vec<u8>>, acks: Sender<io::Result<()>>) {
    for line in lines {
        let done = stdin.write_all(&line).and_then(|()| stdin.flush());
        let failed = done.is_err();
        if acks.send(done).is_err() || failed {
            return;
        }
    }
}

fn read_pipe(mut stdout: impl BufRead, replies: Sender<Result<String, TranslateError>>) {
    loop {
        let line = read_bounded_line(&mut stdout);
        let failed = line.is_err();
        if replies.send(line).is_err() || failed {
            return;
        }
    }
}

fn read_bounded_line(from: &mut impl BufRead) -> Result<String, TranslateError> {
    let mut line = Vec::new();
    let limit = MAX_LINE as u64 + 1;
    let read = from
        .take(limit)
        .read_until(b'\n', &mut line)
        .map_err(TranslateError::Read)?;
    if read == 0 {
        return Err(TranslateError::Closed);
    }
    if line.len() > MAX_LINE {
        return Err(TranslateError::TooLong);
    }
    String::from_utf8(line).map_err(|e| TranslateError::BadReply {
        why: e.to_string(),
        line: String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}

impl Translator for LocalLlmTranslator {
    fn extract_words(&self, text: &str) -> Result<Vec<String>, TranslateError> {
        let line = self.call(&LlmRequest::Extract(text))?;
        let parsed: ExtractReply =
            serde_json::from_str(line.trim_end()).map_err(|e| TranslateError::BadReply {
                why: e.to_string(),
                line,
            })?;
        Ok(parsed.words)
    }

    fn render_word(&self, token: &str) -> Result<String, TranslateError> {
        let line = self.call(&LlmRequest::Render(token))?;
        let parsed: RenderReply =
            serde_json::from_str(line.trim_end()).map_err(|e| TranslateError::BadReply {
                why: e.to_string(),
                line,
            })?;
        Ok(parsed.text)
    }
}

impl Drop for LlmPipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Harness-only first-come `token <-> Word(u8)` map (`0..=255`, `D146`, `D147`,
/// `D239`, `D258`, `D259`). Never visible to `Learner`, `Concepts`, or `Words`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordTable {
    perm: [u8; WORDS],
    by_token: HashMap<String, Word>,
    by_word: [Option<String>; WORDS],
    next_slot: usize,
}

impl Default for WordTable {
    fn default() -> Self {
        Self::new()
    }
}

impl WordTable {
    pub fn new() -> Self {
        Self::with_permutation(std::array::from_fn(|i| i as u8))
    }

    /// Uses a bijective birth permutation `perm` of `0..=255` (`D147` relabel check).
    pub fn with_permutation(perm: [u8; WORDS]) -> Self {
        Self {
            perm,
            by_token: HashMap::new(),
            by_word: std::array::from_fn(|_| None),
            next_slot: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.next_slot
    }

    pub fn is_empty(&self) -> bool {
        self.next_slot == 0
    }

    pub fn lookup(&self, token: &str) -> Option<Word> {
        let norm = token.trim().to_ascii_lowercase();
        self.by_token.get(&norm).copied()
    }

    pub fn token(&self, word: Word) -> Option<&str> {
        self.by_word[usize::from(word.0)].as_deref()
    }

    /// Interns `token` first-come into an opaque `Word(u8)` (`Err(VocabularyFull)` past 256).
    pub fn intern(&mut self, token: &str) -> Result<Word, TalkError> {
        let norm = token.trim().to_ascii_lowercase();
        if let Some(&w) = self.by_token.get(&norm) {
            return Ok(w);
        }
        if self.next_slot >= WORDS {
            return Err(TalkError::VocabularyFull);
        }
        let word = Word(self.perm[self.next_slot]);
        self.next_slot += 1;
        self.by_word[usize::from(word.0)] = Some(norm.clone());
        self.by_token.insert(norm, word);
        Ok(word)
    }
}

/// How an utterance resolves the square passed to `Agent::hear(at, said)` (`D258`, `D259`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    /// Shared attention: the apprentice's current pop-out gaze slot (`#1193`).
    Gaze,
    /// Explicit egocentric `(dx, dy)` offset relative to the agent's current square.
    Offset { dx: i32, dy: i32 },
    /// Body square `(0, 0)` (used for unpointed out-of-view / E1 query utterances).
    Here,
}

impl Target {
    pub fn resolve(self, sim: &Sim, obs: &Observation) -> Pos {
        let (dx, dy) = match self {
            Self::Gaze => {
                let (slot, _) = gaze_index(&obs.view);
                Observation::view_delta(slot)
            }
            Self::Offset { dx, dy } => (dx, dy),
            Self::Here => (0, 0),
        };
        sim.pos().shift(dx, dy)
    }
}

/// One outside input from a [`Person`] before or after a world step (`D258`, `D259`).
#[derive(Debug, Clone, PartialEq)]
pub enum PersonEvent {
    Utterance {
        target: Target,
        word: Word,
        token: Option<String>,
        text: Option<String>,
    },
    Remedy(Remedy),
    TurnDial(Change),
    SwitchWorld {
        world_seed: u64,
    },
    /// Inspection-only query (`:ask`): produces and phrases the current foveal word
    /// without mutating any weights.
    Ask,
    /// Behavioural 1-step E2 speaking turn (`:say`, `D280`, `D287`).
    PromptSay,
}

/// Caregiver-growing-into-teacher driver (`D146`, `D258`, `D259`).
pub trait Person {
    fn before_step(
        &mut self,
        step: u64,
        sim: &Sim,
        obs: &Observation,
    ) -> Result<Vec<PersonEvent>, TalkError>;

    fn after_step(
        &mut self,
        step: u64,
        sim: &Sim,
        outcome: &Outcome,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        let _ = (step, sim, outcome);
        Ok(Vec::new())
    }

    /// True once an interactive driver chose `:quit`.
    fn is_finished(&self) -> bool {
        false
    }

    /// Renders a chosen `Word(u8)` for an `:ask` inspection query (`None` when
    /// no verbal translator/table is attached, e.g. `ScriptedPerson`).
    fn render_ask(&self, word: Word) -> Result<Option<String>, TalkError> {
        let _ = word;
        Ok(None)
    }
}

fn cell_category(cell: Cell) -> usize {
    match cell {
        Cell::Food => CAT_FOOD,
        Cell::Wall => CAT_WALL,
        Cell::Hazard => CAT_HAZARD,
        Cell::Empty => CAT_EMPTY,
    }
}

/// Canonical English token per category for parity & live-teaching checks (`T2`, `T3`).
pub const CATEGORY_TOKENS: [&str; CATEGORIES] = ["food", "wall", "hazard", "empty"];

/// Draws 4 distinct `Word(u8)` symbols plus 1 unspoken `Word` for `seed`.
pub fn draw_person_vocabulary(seed: u64) -> ([Word; CATEGORIES], Word) {
    let mut rng = Rng::new(seed ^ PERSON_VOCAB_SALT);
    let mut pool: Vec<u8> = (0..=255).collect();
    for i in 0..5 {
        let j = i + rng.below(pool.len() - i);
        pool.swap(i, j);
    }
    (
        [Word(pool[0]), Word(pool[1]), Word(pool[2]), Word(pool[3])],
        Word(pool[4]),
    )
}

/// Pure-Rust scripted teacher speaking `Word(u8)` directly under `#1193` shared
/// attention (`Voice(0)`, **zero LLM in the loop**, `D51`, `D145`, `D258`, `D259`).
#[derive(Debug, Clone)]
pub struct ScriptedPerson {
    vocab: [Word; CATEGORIES],
    uniform_rate: f64,
    rng: Rng,
    switch_at: Option<(u64, u64)>,
}

impl ScriptedPerson {
    pub fn new(seed: u64, uniform_rate: f64) -> Self {
        let (vocab, _) = draw_person_vocabulary(seed);
        Self {
            vocab,
            uniform_rate,
            rng: Rng::new(seed ^ PERSON_SALT),
            switch_at: None,
        }
    }

    pub fn with_vocab(mut self, vocab: [Word; CATEGORIES]) -> Self {
        self.vocab = vocab;
        self
    }

    pub fn with_second_world(mut self, at_step: u64, world_seed: u64) -> Self {
        self.switch_at = Some((at_step, world_seed));
        self
    }

    pub fn vocabulary(&self) -> [Word; CATEGORIES] {
        self.vocab
    }

    pub fn decide_speech(&mut self, view: &[Cell; 9]) -> Option<(usize, Word)> {
        let (slot, max_rarity) = gaze_index(view);
        let speak = if max_rarity > 0 {
            true
        } else if self.uniform_rate <= 0.0 {
            false
        } else if self.uniform_rate >= 1.0 {
            true
        } else {
            self.rng.unit() < self.uniform_rate
        };
        speak.then(|| {
            let cat = cell_category(view[slot]);
            (cat, self.vocab[cat])
        })
    }
}

impl Person for ScriptedPerson {
    fn before_step(
        &mut self,
        step: u64,
        _sim: &Sim,
        obs: &Observation,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        let mut events = Vec::new();
        if let Some((switch_step, world_seed)) = self.switch_at
            && step == switch_step
        {
            events.push(PersonEvent::SwitchWorld { world_seed });
            return Ok(events);
        }
        if let Some((_, word)) = self.decide_speech(&obs.view) {
            events.push(PersonEvent::Utterance {
                target: Target::Gaze,
                word,
                token: None,
                text: None,
            });
        }
        Ok(events)
    }
}

/// Paired random-speaker control saying the exact same words per world in
/// Fisher-Yates shuffled order (`D147`, `D258`, `D259`).
#[derive(Debug, Clone)]
pub struct RandomPerson {
    schedule: VecDeque<Option<Word>>,
}

impl RandomPerson {
    pub fn from_utterances(
        seed: u64,
        mut world1: Vec<Option<Word>>,
        mut world2: Vec<Option<Word>>,
    ) -> Self {
        let mut rng = Rng::new(seed ^ RANDOM_PERSON_SALT);
        shuffle_optional_words(&mut world1, &mut rng);
        shuffle_optional_words(&mut world2, &mut rng);
        let mut schedule = VecDeque::with_capacity(world1.len() + world2.len());
        schedule.extend(world1);
        schedule.extend(world2);
        Self { schedule }
    }
}

fn shuffle_optional_words(xs: &mut [Option<Word>], rng: &mut Rng) {
    let mut spoken: Vec<Word> = xs.iter().filter_map(|&w| w).collect();
    for i in (1..spoken.len()).rev() {
        let j = rng.below(i + 1);
        spoken.swap(i, j);
    }
    let mut it = spoken.into_iter();
    for slot in xs.iter_mut() {
        if slot.is_some() {
            *slot = it.next();
        }
    }
}

impl Person for RandomPerson {
    fn before_step(
        &mut self,
        _step: u64,
        _sim: &Sim,
        _obs: &Observation,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        let mut events = Vec::new();
        if let Some(Some(word)) = self.schedule.pop_front() {
            events.push(PersonEvent::Utterance {
                target: Target::Gaze,
                word,
                token: None,
                text: None,
            });
        }
        Ok(events)
    }
}

/// Interactive / line-driven [`Person`] translating human text through a
/// stateless [`Translator`] and harness-only [`WordTable`] (`bin talk`, `D258`, `D259`).
pub struct LivePerson<'a> {
    lines: Box<dyn BufRead + 'a>,
    translator: &'a dyn Translator,
    table: &'a mut WordTable,
    silent_remaining: usize,
    pending_after: Vec<PersonEvent>,
    finished: bool,
}

impl<'a> LivePerson<'a> {
    pub fn new(
        lines: impl BufRead + 'a,
        translator: &'a dyn Translator,
        table: &'a mut WordTable,
    ) -> Self {
        Self {
            lines: Box::new(lines),
            translator,
            table,
            silent_remaining: 0,
            pending_after: Vec::new(),
            finished: false,
        }
    }

    fn parse_dial(name: &str) -> Result<Dial, TalkError> {
        serde_json::from_value(serde_json::Value::String(name.to_string()))
            .map_err(|_| TalkError::Command(format!("unknown dial `{name}`")))
    }

    fn translate_utterance(
        &mut self,
        target: Target,
        raw_text: &str,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        let tokens = translate_in(self.translator, raw_text)?;
        let mut out = Vec::with_capacity(tokens.len());
        for tok in tokens {
            let word = self.table.intern(&tok)?;
            out.push(PersonEvent::Utterance {
                target,
                word,
                token: Some(tok),
                text: Some(raw_text.to_string()),
            });
        }
        Ok(out)
    }
}

impl Person for LivePerson<'_> {
    fn before_step(
        &mut self,
        step: u64,
        _sim: &Sim,
        _obs: &Observation,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        if self.finished {
            return Ok(Vec::new());
        }
        if self.silent_remaining > 0 {
            self.silent_remaining -= 1;
            return Ok(Vec::new());
        }

        let mut events = Vec::new();
        loop {
            let mut buf = String::new();
            let n = self.lines.read_line(&mut buf)?;
            if n == 0 {
                self.finished = true;
                return Ok(events);
            }
            let line = buf.trim();
            if line.is_empty() || line == ":step" {
                return Ok(events);
            }
            if let Some(rest) = line.strip_prefix(":step ") {
                let count: usize = rest
                    .trim()
                    .parse()
                    .map_err(|_| TalkError::Command(format!("bad :step count `{rest}`")))?;
                if count == 0 {
                    continue;
                }
                self.silent_remaining = count - 1;
                return Ok(events);
            }
            if line == ":quit" || line == ":q" {
                self.finished = true;
                return Ok(events);
            }
            if line == ":feed" {
                self.pending_after.push(PersonEvent::Remedy(Remedy::Feed));
                return Ok(events);
            }
            if line == ":soothe" {
                self.pending_after.push(PersonEvent::Remedy(Remedy::Soothe));
                return Ok(events);
            }
            if line == ":ask" {
                events.push(PersonEvent::Ask);
                return Ok(events);
            }
            if line == ":say" {
                events.push(PersonEvent::PromptSay);
                return Ok(events);
            }
            if let Some(rest) = line.strip_prefix(":dial ") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() != 2 {
                    return Err(TalkError::Command(
                        "usage: :dial <snake_case_name> <value>".into(),
                    ));
                }
                let dial = Self::parse_dial(parts[0])?;
                let value: f64 = parts[1]
                    .parse()
                    .map_err(|_| TalkError::Command(format!("bad dial value `{}`", parts[1])))?;
                events.push(PersonEvent::TurnDial(Change {
                    step: step as usize,
                    dial,
                    value,
                }));
                continue;
            }
            if let Some(rest) = line.strip_prefix(":world ") {
                let world_seed: u64 = rest
                    .trim()
                    .parse()
                    .map_err(|_| TalkError::Command(format!("bad :world seed `{rest}`")))?;
                events.push(PersonEvent::SwitchWorld { world_seed });
                continue;
            }
            if let Some(rest) = line.strip_prefix(":here ") {
                events.extend(self.translate_utterance(Target::Here, rest.trim())?);
                return Ok(events);
            }
            if let Some(rest) = line.strip_prefix(":at ") {
                let mut it = rest.splitn(3, char::is_whitespace);
                let dx: i32 = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| TalkError::Command("usage: :at <dx> <dy> <text>".into()))?;
                let dy: i32 = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| TalkError::Command("usage: :at <dx> <dy> <text>".into()))?;
                let text = it
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| TalkError::Command("usage: :at <dx> <dy> <text>".into()))?;
                events.extend(self.translate_utterance(Target::Offset { dx, dy }, text)?);
                return Ok(events);
            }
            if line.starts_with(':') {
                return Err(TalkError::Command(format!("unknown command `{line}`")));
            }
            events.extend(self.translate_utterance(Target::Gaze, line)?);
            return Ok(events);
        }
    }

    fn after_step(
        &mut self,
        _step: u64,
        _sim: &Sim,
        _outcome: &Outcome,
    ) -> Result<Vec<PersonEvent>, TalkError> {
        Ok(std::mem::take(&mut self.pending_after))
    }

    fn is_finished(&self) -> bool {
        self.finished
    }

    fn render_ask(&self, word: Word) -> Result<Option<String>, TalkError> {
        match self.table.token(word) {
            Some(tok) => Ok(Some(translate_out(self.translator, tok)?)),
            None => Ok(None),
        }
    }
}

/// Serializable DTOs for `transcript.jsonl` (`D258`, `D259`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConceptConfig {
    pub recruit: f64,
    pub cap: usize,
}

impl From<concepts::Settings> for ConceptConfig {
    fn from(s: concepts::Settings) -> Self {
        Self {
            recruit: s.recruit,
            cap: s.cap,
        }
    }
}

impl From<ConceptConfig> for concepts::Settings {
    fn from(c: ConceptConfig) -> Self {
        Self {
            recruit: c.recruit,
            cap: c.cap,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WordConfig {
    pub rate: f64,
    pub decay: f64,
    pub contrast: f64,
}

impl From<words::Settings> for WordConfig {
    fn from(s: words::Settings) -> Self {
        Self {
            rate: s.rate,
            decay: s.decay,
            contrast: s.contrast,
        }
    }
}

impl From<WordConfig> for words::Settings {
    fn from(c: WordConfig) -> Self {
        Self {
            rate: c.rate,
            decay: c.decay,
            contrast: c.contrast,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GazeConfig {
    pub uniform_rate: f64,
    pub focus: f64,
    pub surround: f64,
}

impl From<gaze::Settings> for GazeConfig {
    fn from(s: gaze::Settings) -> Self {
        Self {
            uniform_rate: s.uniform_rate,
            focus: s.focus,
            surround: s.surround,
        }
    }
}

impl From<GazeConfig> for gaze::Settings {
    fn from(c: GazeConfig) -> Self {
        Self {
            uniform_rate: c.uniform_rate,
            focus: c.focus,
            surround: c.surround,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct E1Config {
    pub orient_gain: f64,
}

impl Default for E1Config {
    fn default() -> Self {
        e1::Settings::PINNED.into()
    }
}

impl From<e1::Settings> for E1Config {
    fn from(s: e1::Settings) -> Self {
        Self {
            orient_gain: s.orient_gain,
        }
    }
}

impl From<E1Config> for e1::Settings {
    fn from(c: E1Config) -> Self {
        Self {
            orient_gain: c.orient_gain,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct E3Config {
    pub map_gain: f64,
    pub word_decay: f64,
}

impl Default for E3Config {
    fn default() -> Self {
        e3::Settings::PINNED.into()
    }
}

impl From<e3::Settings> for E3Config {
    fn from(s: e3::Settings) -> Self {
        Self {
            map_gain: s.map_gain,
            word_decay: s.word_decay,
        }
    }
}

impl From<E3Config> for e3::Settings {
    fn from(c: E3Config) -> Self {
        Self {
            map_gain: c.map_gain,
            word_decay: c.word_decay,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct E2Config {
    pub spontaneous_rate: f64,
    pub say_urge: f64,
}

impl Default for E2Config {
    fn default() -> Self {
        e2::Settings::OFF.into()
    }
}

impl From<e2::Settings> for E2Config {
    fn from(s: e2::Settings) -> Self {
        Self {
            spontaneous_rate: s.spontaneous_rate,
            say_urge: s.say_urge,
        }
    }
}

impl From<E2Config> for e2::Settings {
    fn from(c: E2Config) -> Self {
        Self {
            spontaneous_rate: c.spontaneous_rate,
            say_urge: c.say_urge,
        }
    }
}

/// Complete perceptual, verbal, orienting, map-imagery, and E2 speech settings for [`TalkSession`] (`D275`, `D287`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TalkSettings {
    pub e4: E4Config,
    pub concepts: concepts::Settings,
    pub words: words::Settings,
    pub gaze: gaze::Settings,
    pub e1: e1::Settings,
    pub e3: e3::Settings,
    pub e2: e2::Settings,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct E4Config {
    pub enabled: bool,
}

impl TalkSettings {
    pub const PINNED: Self = Self {
        concepts: concepts::Settings::PINNED,
        words: words::Settings::PINNED,
        gaze: gaze::Settings::PINNED,
        e1: e1::Settings::PINNED,
        e3: e3::Settings::PINNED,
        e2: e2::Settings::OFF,
        e4: E4Config { enabled: false },
    };
}

impl Default for TalkSettings {
    fn default() -> Self {
        Self::PINNED
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecordPhase {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoggedRemedy {
    Feed,
    Soothe,
}

impl From<Remedy> for LoggedRemedy {
    fn from(r: Remedy) -> Self {
        match r {
            Remedy::Feed => Self::Feed,
            Remedy::Soothe => Self::Soothe,
        }
    }
}

impl From<LoggedRemedy> for Remedy {
    fn from(r: LoggedRemedy) -> Self {
        match r {
            LoggedRemedy::Feed => Self::Feed,
            LoggedRemedy::Soothe => Self::Soothe,
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// One self-tagged JSON line in `DIR/transcript.jsonl` (`D258`, `D259`, `Q90`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TranscriptRecord {
    Header {
        version: u32,
        seed: u64,
        world_seed: u64,
        #[serde(default, skip_serializing_if = "is_false")]
        bushes: bool,
        dials: Dials,
        concepts: ConceptConfig,
        words: WordConfig,
        gaze: GazeConfig,
        #[serde(default)]
        e1: E1Config,
        #[serde(default)]
        e3: E3Config,
        #[serde(default)]
        e2: E2Config,
        #[serde(default)]
        e4: E4Config,
    },
    /// Outside-input `:say` prompt triggering a 1-step E2 `Action::Say(Word)` turn (`D280`, `D287`, `Q90`).
    Prompt {
        step: u64,
    },
    Heard {
        step: u64,
        phase: RecordPhase,
        voice: u8,
        word: u8,
        at: Pos,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    Remedy {
        step: u64,
        phase: RecordPhase,
        remedy: LoggedRemedy,
    },
    Dial {
        step: u64,
        phase: RecordPhase,
        dial: Dial,
        value: f64,
        from: f64,
        to: f64,
    },
    World {
        step: u64,
        world_seed: u64,
    },
    Step {
        step: u64,
        action: Action,
        event: Event,
        energy: u32,
        slept: bool,
        gaze: usize,
        concept: usize,
    },
    /// Changed `w2c` (`(word, concept, weight)`) and `c2w` (`(concept, word, weight)`)
    /// entries only, compared by `f64::to_bits` (`docs/conversation § Safety`).
    Links {
        step: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        w2c: Vec<(u8, usize, f64)>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        c2w: Vec<(usize, u8, f64)>,
    },
    /// Display-only inspection or reserved M6 `#1737` `Action::Say` record.
    Said {
        step: u64,
        word: u8,
        rendered: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct CareBody {
    pub(crate) discomfort: f64,
    distress: f64,
}

impl CareBody {
    pub(crate) fn feel(&mut self, event: Event, unanswered_cry: bool) {
        self.discomfort *= DISCOMFORT_KEEP;
        self.distress *= DISTRESS_KEEP;
        self.discomfort += match event {
            Event::Hurt => HURT,
            Event::Bumped => BUMP,
            _ => 0.0,
        };
        if unanswered_cry {
            self.distress += DISTRESS_RISE;
        }
        self.discomfort = self.discomfort.min(1.0);
        self.distress = self.distress.min(1.0);
    }

    pub(crate) fn needs(&self, energy: u32) -> Needs {
        Needs {
            hunger: hunger(energy),
            discomfort: self.discomfort,
            distress: self.distress,
        }
    }
}

/// Complete talk session state holding `Sim`, [`E3Mind`] (driving `Learner`
/// behind [`companion_table`] plus `(Net, foveal Concepts, Words)` and live E1
/// directional orienting + E3 remembered-food map navigation, `D275`), caregiver
/// body needs, and transcript records (`D258`, `D259`, `D275`).
#[derive(Clone)]
pub struct TalkSession {
    seed: u64,
    world_seed: u64,
    step: u64,
    base_config: Config,
    dials: Dials,
    sim: Sim,
    mind: E3Mind,
    body: CareBody,
    settings: TalkSettings,
    records: Vec<TranscriptRecord>,
    ask_log: Vec<Option<String>>,
}

impl TalkSession {
    pub fn new(seed: u64, dials: Dials) -> Result<Self, TalkError> {
        Self::with_full_settings(seed, seed, Config::default(), dials, TalkSettings::PINNED)
    }

    pub fn with_settings(
        seed: u64,
        world_seed: u64,
        base_config: Config,
        dials: Dials,
        concept_settings: concepts::Settings,
        word_settings: words::Settings,
        gaze_settings: gaze::Settings,
    ) -> Result<Self, TalkError> {
        Self::with_full_settings(
            seed,
            world_seed,
            base_config,
            dials,
            TalkSettings {
                concepts: concept_settings,
                words: word_settings,
                gaze: gaze_settings,
                e1: e1::Settings::PINNED,
                e3: e3::Settings::PINNED,
                e2: e2::Settings::OFF,
                e4: E4Config { enabled: false },
            },
        )
    }

    pub fn with_full_settings(
        seed: u64,
        world_seed: u64,
        base_config: Config,
        dials: Dials,
        settings: TalkSettings,
    ) -> Result<Self, TalkError> {
        let dials = dials.check()?;
        let world_cfg = dials.world(base_config.clone());
        let sim = Sim::new(world_cfg, world_seed)?;
        let learner = dials
            .setting(Setting::default())
            .mind(seed)
            .routed(if settings.e4.enabled {
                crate::routing::Table::conversing()
            } else {
                companion_table()
            });
        let e3_life = e3::Life {
            concepts: settings.concepts,
            words: settings.words,
            gaze: settings.gaze,
            e1: settings.e1,
            e3: settings.e3,
            first: FIRST_STEPS,
            new: NEW_STEPS,
        };
        let mut mind = E3Mind::with_learner(learner, seed, e3_life)
            .map(|m| m.with_e2(settings.e2))
            .map_err(|e| match e {
                e3::E3Error::Sim(se) => TalkError::Sim(se),
                e3::E3Error::Concepts(ce) => TalkError::Concepts(ce),
                e3::E3Error::Talk(te) => te,
                e3::E3Error::ProbeToken(s) => TalkError::Transcript(s),
            })?;
        mind.new_world();
        let body = CareBody::default();
        mind.sense(body.needs(sim.energy()));

        let bushes = matches!(base_config.regrowth, crate::sim::Regrowth::InPlace { .. });
        let header = TranscriptRecord::Header {
            version: TRANSCRIPT_VERSION,
            seed,
            world_seed,
            bushes,
            dials,
            concepts: settings.concepts.into(),
            words: settings.words.into(),
            gaze: settings.gaze.into(),
            e1: settings.e1.into(),
            e3: settings.e3.into(),
            e2: settings.e2.into(),
            e4: settings.e4,
        };
        Ok(Self {
            seed,
            world_seed,
            step: 0,
            base_config,
            dials,
            sim,
            mind,
            body,
            settings,
            records: vec![header],
            ask_log: Vec::new(),
        })
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn step(&self) -> u64 {
        self.step
    }

    pub fn dials(&self) -> Dials {
        self.dials
    }

    pub fn sim(&self) -> &Sim {
        &self.sim
    }

    pub fn mind(&self) -> &E3Mind {
        &self.mind
    }

    pub fn learner(&self) -> &Learner {
        self.mind.learner()
    }

    pub fn net(&self) -> &Net {
        self.mind.net()
    }

    pub fn concepts(&self) -> &Concepts {
        self.mind.concepts()
    }

    pub fn words(&self) -> &Words {
        self.mind.words()
    }

    pub fn words_mut(&mut self) -> &mut Words {
        self.mind.words_mut()
    }

    pub fn concept_settings(&self) -> concepts::Settings {
        self.settings.concepts
    }

    pub fn word_settings(&self) -> words::Settings {
        self.settings.words
    }

    pub fn gaze_settings(&self) -> gaze::Settings {
        self.settings.gaze
    }

    pub fn e1_settings(&self) -> e1::Settings {
        self.settings.e1
    }

    pub fn e3_settings(&self) -> e3::Settings {
        self.settings.e3
    }

    pub fn e2_settings(&self) -> e2::Settings {
        self.settings.e2
    }

    pub fn records(&self) -> &[TranscriptRecord] {
        &self.records
    }

    pub fn ask_log(&self) -> &[Option<String>] {
        &self.ask_log
    }

    /// Switches to a new world built from `world_seed` under current [`Dials`],
    /// firing `E3Mind::new_world()` and logging [`TranscriptRecord::World`] (`D244`, `D259`, `D275`).
    pub fn switch_world(&mut self, world_seed: u64) -> Result<(), TalkError> {
        self.world_seed = world_seed;
        self.sim = Sim::new(self.dials.world(self.base_config.clone()), world_seed)?;
        if self.sim.t() == 0 {
            self.mind.new_world();
        }
        self.mind.sense(self.body.needs(self.sim.energy()));
        self.records.push(TranscriptRecord::World {
            step: self.step,
            world_seed,
        });
        Ok(())
    }

    fn wake_relative(&self, world_pos: Pos) -> Pos {
        let origin = self.sim.start();
        world_pos.shift(-origin.x, -origin.y)
    }

    fn snapshot_word_bits(&self) -> (Vec<Vec<u64>>, Vec<[u64; WORDS]>) {
        let words = self.mind.words();
        let n_c = words.concepts_len();
        let w2c = (0..WORDS)
            .map(|wi| {
                words
                    .w2c_row(Word(wi as u8))
                    .iter()
                    .map(|v| v.to_bits())
                    .collect()
            })
            .collect();
        let c2w = (0..n_c)
            .map(|ci| {
                words
                    .c2w_row(ci)
                    .map_or([0u64; WORDS], |r| r.map(f64::to_bits))
            })
            .collect();
        (w2c, c2w)
    }

    fn record_link_deltas(&mut self, before: &(Vec<Vec<u64>>, Vec<[u64; WORDS]>)) {
        let words = self.mind.words();
        let n_c = words.concepts_len();
        let mut w2c_diff = Vec::new();
        for (wi, old_row) in before.0.iter().enumerate().take(WORDS) {
            let row = words.w2c_row(Word(wi as u8));
            for (ci, &val) in row.iter().enumerate() {
                let old_bits = old_row.get(ci).copied().unwrap_or(0);
                if val.to_bits() != old_bits {
                    w2c_diff.push((wi as u8, ci, val));
                }
            }
        }
        let mut c2w_diff = Vec::new();
        for ci in 0..n_c {
            if let Some(row) = words.c2w_row(ci) {
                let old_row = before.1.get(ci);
                for (wi, &val) in row.iter().enumerate() {
                    let old_bits = old_row.map_or(0, |r| r[wi]);
                    if val.to_bits() != old_bits {
                        c2w_diff.push((ci, wi as u8, val));
                    }
                }
            }
        }
        if !w2c_diff.is_empty() || !c2w_diff.is_empty() {
            self.records.push(TranscriptRecord::Links {
                step: self.step,
                w2c: w2c_diff,
                c2w: c2w_diff,
            });
        }
    }

    fn apply_remedy(&mut self, phase: RecordPhase, remedy: Remedy, outcome: Option<&mut Outcome>) {
        match remedy {
            Remedy::Feed => {
                self.sim.feed(FEED);
                if let Some(out) = outcome {
                    out.energy = self.sim.energy();
                }
            }
            Remedy::Soothe => {
                self.body.discomfort = 0.0;
            }
        }
        self.records.push(TranscriptRecord::Remedy {
            step: self.step,
            phase,
            remedy: remedy.into(),
        });
    }

    /// Advances one world step with `person` (including optional `:ask`
    /// inspection queries rendered via [`Person::render_ask`] without mutating weights).
    pub fn step_with(&mut self, person: &mut dyn Person) -> Result<bool, TalkError> {
        let obs0 = self.sim.observe();
        let before_events = person.before_step(self.step, &self.sim, &obs0)?;
        if person.is_finished() && before_events.is_empty() {
            return Ok(false);
        }

        let mut asked = false;
        for ev in before_events {
            match ev {
                PersonEvent::SwitchWorld { world_seed } => {
                    self.switch_world(world_seed)?;
                }
                PersonEvent::TurnDial(mut change) => {
                    change.step = self.step as usize;
                    let turned =
                        self.dials
                            .turn(change, self.mind.learner_mut(), Some(&mut self.sim))?;
                    self.records.push(TranscriptRecord::Dial {
                        step: self.step,
                        phase: RecordPhase::Before,
                        dial: turned.dial,
                        value: change.value,
                        from: turned.from,
                        to: turned.to,
                    });
                }
                PersonEvent::Remedy(remedy) => {
                    self.apply_remedy(RecordPhase::Before, remedy, None);
                    self.mind.sense(self.body.needs(self.sim.energy()));
                    self.mind.tended();
                }
                PersonEvent::Utterance {
                    target,
                    word,
                    token,
                    text,
                } => {
                    let obs_now = self.sim.observe();
                    let world_at = target.resolve(&self.sim, &obs_now);
                    let rel = self.wake_relative(world_at);
                    self.mind.hear_target(
                        target,
                        Said {
                            voice: TEACHER_VOICE,
                            word,
                        },
                    );
                    self.records.push(TranscriptRecord::Heard {
                        step: self.step,
                        phase: RecordPhase::Before,
                        voice: TEACHER_VOICE.0,
                        word: word.0,
                        at: rel,
                        target: Some(target),
                        token,
                        text,
                    });
                }
                PersonEvent::Ask => {
                    asked = true;
                }
                PersonEvent::PromptSay => {
                    self.mind.prompt_say();
                    self.records
                        .push(TranscriptRecord::Prompt { step: self.step });
                }
            }
        }

        let obs = self.sim.observe();
        if asked {
            let (g_slot, _) = gaze_index(&obs.view);
            let g_delta = Observation::view_delta(g_slot);
            let x_fov = foveated_input(
                &obs.view,
                g_delta,
                self.settings.gaze.focus,
                self.settings.gaze.surround,
            );
            let h_fov = self.mind.net().hidden(&x_fov);
            let c_near = self.mind.concepts().nearest(&h_fov);
            let chosen = c_near.and_then(|c| self.mind.words().produce_concept(c));
            let reply = if let Some(w) = chosen
                && let Some(phrased) = person.render_ask(w)?
            {
                self.records.push(TranscriptRecord::Said {
                    step: self.step,
                    word: w.0,
                    rendered: phrased.clone(),
                });
                Some(phrased)
            } else {
                None
            };
            self.ask_log.push(reply);
        }

        let before_bits = self.snapshot_word_bits();
        let action = self.mind.act(&obs);
        if let Action::Say(w) = action {
            let reply = if let Some(phrased) = person.render_ask(w)? {
                self.records.push(TranscriptRecord::Said {
                    step: self.step,
                    word: w.0,
                    rendered: phrased.clone(),
                });
                Some(phrased)
            } else {
                None
            };
            self.ask_log.push(reply);
        }
        let (g_slot, winner) = self.mind.last_gaze_concept();
        let n_concepts = self.mind.concepts().list().len();

        let mut outcome = self.sim.step(action);
        let cried = matches!(action, Action::Cry(_));
        self.body.feel(outcome.event, cried);

        let after_events = person.after_step(self.step, &self.sim, &outcome)?;
        let mut tended_after = false;
        let mut taught_after: Vec<Word> = Vec::new();
        for ev in after_events {
            match ev {
                PersonEvent::Remedy(remedy) => {
                    self.apply_remedy(RecordPhase::After, remedy, Some(&mut outcome));
                    tended_after = true;
                }
                PersonEvent::TurnDial(mut change) => {
                    change.step = self.step as usize;
                    let turned =
                        self.dials
                            .turn(change, self.mind.learner_mut(), Some(&mut self.sim))?;
                    self.records.push(TranscriptRecord::Dial {
                        step: self.step,
                        phase: RecordPhase::After,
                        dial: turned.dial,
                        value: change.value,
                        from: turned.from,
                        to: turned.to,
                    });
                }
                PersonEvent::Utterance {
                    target,
                    word,
                    token,
                    text,
                } => {
                    let obs_after = self.sim.observe();
                    let world_at = target.resolve(&self.sim, &obs_after);
                    let rel = self.wake_relative(world_at);
                    match target {
                        Target::Here => {
                            self.mind.hear_target(
                                Target::Here,
                                Said {
                                    voice: TEACHER_VOICE,
                                    word,
                                },
                            );
                        }
                        Target::Gaze | Target::Offset { .. } => {
                            taught_after.push(word);
                        }
                    }
                    self.records.push(TranscriptRecord::Heard {
                        step: self.step,
                        phase: RecordPhase::After,
                        voice: TEACHER_VOICE.0,
                        word: word.0,
                        at: rel,
                        target: Some(target),
                        token,
                        text,
                    });
                }
                PersonEvent::SwitchWorld { world_seed } => {
                    self.switch_world(world_seed)?;
                }
                PersonEvent::Ask | PersonEvent::PromptSay => {}
            }
        }

        for w in taught_after {
            self.mind.words_mut().step(winner, n_concepts, Some(w));
        }

        self.mind.sense(self.body.needs(self.sim.energy()));
        self.mind.feel(&outcome);
        if tended_after {
            self.mind.tended();
        }

        if !outcome.slept {
            let next_obs = self.sim.observe();
            self.mind.learn_physics(&obs, action, &outcome, &next_obs);
        }

        self.record_link_deltas(&before_bits);
        self.records.push(TranscriptRecord::Step {
            step: self.step,
            action,
            event: outcome.event,
            energy: outcome.energy,
            slept: outcome.slept,
            gaze: g_slot,
            concept: winner,
        });
        self.step += 1;
        Ok(true)
    }

    /// Runs up to `max_steps` steps (or until `person.is_finished()`).
    pub fn run_steps(
        &mut self,
        person: &mut dyn Person,
        max_steps: usize,
    ) -> Result<usize, TalkError> {
        let mut ran = 0;
        for _ in 0..max_steps {
            if !self.step_with(person)? {
                break;
            }
            ran += 1;
        }
        Ok(ran)
    }

    /// Writes `transcript.jsonl` to `path` (`docs/conversation § Safety`).
    pub fn write_transcript(&self, path: &Path) -> Result<(), TalkError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let mut out = String::new();
        for rec in &self.records {
            out.push_str(&serde_json::to_string(rec)?);
            out.push('\n');
        }
        fs::write(path, out)?;
        Ok(())
    }

    /// Exact IEEE-754 bit-for-bit mind state equivalence check (`Q90`, `D259`, `D275`).
    pub fn matches_mind_bits(&self, other: &Self) -> bool {
        let goal_bits = |g: Option<(Word, f64)>| g.map(|(w, tr)| (w, tr.to_bits()));
        if !self.learner().tasks.same_bits(&other.learner().tasks)
            || self.seed != other.seed
            || self.world_seed != other.world_seed
            || self.step != other.step
            || self.dials != other.dials
            || self.sim != other.sim
            || self.body.discomfort.to_bits() != other.body.discomfort.to_bits()
            || self.body.distress.to_bits() != other.body.distress.to_bits()
            || self.mind.place() != other.mind.place()
            || self.mind.surprise().to_bits() != other.mind.surprise().to_bits()
            || self.mind.speech_turns() != other.mind.speech_turns()
            || goal_bits(self.mind.active_goal()) != goal_bits(other.mind.active_goal())
        {
            return false;
        }
        if !same_f64_bits(&self.mind.net().params(), &other.mind.net().params()) {
            return false;
        }
        let cl_a = self.mind.concepts().list();
        let cl_b = other.mind.concepts().list();
        if cl_a.len() != cl_b.len()
            || !cl_a.iter().zip(cl_b).all(|(a, b)| {
                a.wins == b.wins
                    && a.born == b.born
                    && a.last == b.last
                    && same_f64_bits(&a.centroid, &b.centroid)
            })
        {
            return false;
        }
        if self.mind.words().heard_order() != other.mind.words().heard_order()
            || self.mind.words().concepts_len() != other.mind.words().concepts_len()
            || self.snapshot_word_bits() != other.snapshot_word_bits()
        {
            return false;
        }
        for dy in -5..=5 {
            for dx in -5..=5 {
                let p = Pos { x: dx, y: dy };
                if self.mind.believes(p) != other.mind.believes(p) {
                    return false;
                }
            }
        }
        true
    }
}

fn same_f64_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

/// Replays a saved `transcript.jsonl` from `path` using **only** `header` plus
/// authoritative outside-input records (`heard`, `remedy`, `dial`, `world`) —
/// **never** invoking any [`Translator`] (`docs/conversation § Safety`, `Q90`, `D258`, `D259`).
pub fn replay_session(path: &Path) -> Result<TalkSession, TalkError> {
    let text = fs::read_to_string(path)?;
    replay_transcript_str(&text)
}

/// Replays a JSONL transcript string with **no [`Translator`]** (`Q90`).
pub fn replay_transcript_str(text: &str) -> Result<TalkSession, TalkError> {
    let mut records = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        records.push(serde_json::from_str::<TranscriptRecord>(line)?);
    }
    let Some(TranscriptRecord::Header {
        version,
        seed,
        world_seed,
        bushes,
        dials,
        concepts,
        words,
        gaze,
        e1,
        e3,
        e2,
        e4,
    }) = records.first().cloned()
    else {
        return Err(TalkError::Transcript(
            "transcript must start with a header record".into(),
        ));
    };
    if version != TRANSCRIPT_VERSION {
        return Err(TalkError::Transcript(format!(
            "unsupported transcript version {version}"
        )));
    }

    let mut total_steps = 0u64;
    let mut by_step_before: HashMap<u64, Vec<TranscriptRecord>> = HashMap::new();
    let mut by_step_after: HashMap<u64, Vec<TranscriptRecord>> = HashMap::new();

    for rec in records.into_iter().skip(1) {
        match &rec {
            TranscriptRecord::Step { step, .. } => {
                total_steps = total_steps.max(*step + 1);
            }
            TranscriptRecord::World { step, .. } => {
                total_steps = total_steps.max(*step);
                by_step_before.entry(*step).or_default().push(rec);
            }
            TranscriptRecord::Prompt { step } => {
                total_steps = total_steps.max(*step + 1);
                by_step_before.entry(*step).or_default().push(rec);
            }
            TranscriptRecord::Heard { step, phase, .. }
            | TranscriptRecord::Remedy { step, phase, .. }
            | TranscriptRecord::Dial { step, phase, .. } => {
                total_steps = total_steps.max(*step + 1);
                match phase {
                    RecordPhase::Before => by_step_before.entry(*step).or_default().push(rec),
                    RecordPhase::After => by_step_after.entry(*step).or_default().push(rec),
                }
            }
            TranscriptRecord::Links { .. }
            | TranscriptRecord::Said { .. }
            | TranscriptRecord::Header { .. } => {}
        }
    }

    let base_config = if bushes {
        crate::life::bushes()
    } else {
        Config::default()
    };
    let mut session = TalkSession::with_full_settings(
        seed,
        world_seed,
        base_config,
        dials,
        TalkSettings {
            concepts: concepts.into(),
            words: words.into(),
            gaze: gaze.into(),
            e1: e1.into(),
            e3: e3.into(),
            e2: e2.into(),
            e4,
        },
    )?;

    for s in 0..total_steps {
        if let Some(evs) = by_step_before.remove(&s) {
            for ev in evs {
                match ev {
                    TranscriptRecord::World { world_seed, .. } => {
                        session.switch_world(world_seed)?;
                    }
                    TranscriptRecord::Prompt { .. } => {
                        session.mind.prompt_say();
                        session.records.push(TranscriptRecord::Prompt { step: s });
                    }
                    TranscriptRecord::Dial { dial, value, .. } => {
                        let change = Change {
                            step: s as usize,
                            dial,
                            value,
                        };
                        let turned = session.dials.turn(
                            change,
                            session.mind.learner_mut(),
                            Some(&mut session.sim),
                        )?;
                        session.records.push(TranscriptRecord::Dial {
                            step: s,
                            phase: RecordPhase::Before,
                            dial: turned.dial,
                            value,
                            from: turned.from,
                            to: turned.to,
                        });
                    }
                    TranscriptRecord::Remedy { remedy, .. } => {
                        let r: Remedy = remedy.into();
                        session.apply_remedy(RecordPhase::Before, r, None);
                        session.mind.sense(session.body.needs(session.sim.energy()));
                        session.mind.tended();
                    }
                    TranscriptRecord::Heard {
                        voice,
                        word,
                        at,
                        target,
                        ..
                    } => {
                        // Replay reads ONLY (voice, word, at, target) — token & text are ignored (`D146`, `Q90`, `D275`).
                        let w = Word(word);
                        let said = Said {
                            voice: crate::body::Voice(voice),
                            word: w,
                        };
                        if let Some(tgt) = target {
                            session.mind.hear_target(tgt, said);
                        } else {
                            session.mind.hear(at, said);
                        }
                        session.records.push(TranscriptRecord::Heard {
                            step: s,
                            phase: RecordPhase::Before,
                            voice,
                            word,
                            at,
                            target,
                            token: None,
                            text: None,
                        });
                    }
                    _ => {}
                }
            }
        }

        let obs = session.sim.observe();
        let before_bits = session.snapshot_word_bits();
        let action = session.mind.act(&obs);
        let (g_slot, winner) = session.mind.last_gaze_concept();
        let n_concepts = session.mind.concepts().list().len();

        let mut outcome = session.sim.step(action);
        let cried = matches!(action, Action::Cry(_));
        session.body.feel(outcome.event, cried);

        let mut tended_after = false;
        let mut taught_after: Vec<Word> = Vec::new();
        if let Some(evs) = by_step_after.remove(&s) {
            for ev in evs {
                match ev {
                    TranscriptRecord::Remedy { remedy, .. } => {
                        let r: Remedy = remedy.into();
                        session.apply_remedy(RecordPhase::After, r, Some(&mut outcome));
                        tended_after = true;
                    }
                    TranscriptRecord::Dial { dial, value, .. } => {
                        let change = Change {
                            step: s as usize,
                            dial,
                            value,
                        };
                        let turned = session.dials.turn(
                            change,
                            session.mind.learner_mut(),
                            Some(&mut session.sim),
                        )?;
                        session.records.push(TranscriptRecord::Dial {
                            step: s,
                            phase: RecordPhase::After,
                            dial: turned.dial,
                            value,
                            from: turned.from,
                            to: turned.to,
                        });
                    }
                    TranscriptRecord::Heard {
                        voice,
                        word,
                        at,
                        target,
                        ..
                    } => {
                        let w = Word(word);
                        let eff_target = target.unwrap_or_else(|| {
                            let obs_after = session.sim.observe();
                            if at == obs_after.offset {
                                Target::Here
                            } else {
                                Target::Gaze
                            }
                        });
                        match eff_target {
                            Target::Here => session.mind.hear_target(
                                Target::Here,
                                Said {
                                    voice: crate::body::Voice(voice),
                                    word: w,
                                },
                            ),
                            Target::Gaze | Target::Offset { .. } => taught_after.push(w),
                        }
                        session.records.push(TranscriptRecord::Heard {
                            step: s,
                            phase: RecordPhase::After,
                            voice,
                            word,
                            at,
                            target,
                            token: None,
                            text: None,
                        });
                    }
                    _ => {}
                }
            }
        }

        for w in taught_after {
            session.mind.words_mut().step(winner, n_concepts, Some(w));
        }

        session.mind.sense(session.body.needs(session.sim.energy()));
        session.mind.feel(&outcome);
        if tended_after {
            session.mind.tended();
        }

        if !outcome.slept {
            let next_obs = session.sim.observe();
            session
                .mind
                .learn_physics(&obs, action, &outcome, &next_obs);
        }

        session.record_link_deltas(&before_bits);
        session.records.push(TranscriptRecord::Step {
            step: s,
            action,
            event: outcome.event,
            energy: outcome.energy,
            slept: outcome.slept,
            gaze: g_slot,
            concept: winner,
        });
        session.step += 1;
    }

    // Handle any trailing `:world` switch emitted after the final step.
    if let Some(evs) = by_step_before.remove(&total_steps) {
        for ev in evs {
            if let TranscriptRecord::World { world_seed, .. } = ev {
                session.switch_world(world_seed)?;
            }
        }
    }

    Ok(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Dir;
    use std::io::Cursor;

    struct HallucinatingTranslator;

    impl Translator for HallucinatingTranslator {
        fn extract_words(&self, _text: &str) -> Result<Vec<String>, TranslateError> {
            Ok(vec!["food".into(), "banana".into()])
        }

        fn render_word(&self, token: &str) -> Result<String, TranslateError> {
            Ok(format!("eat tasty {token}"))
        }
    }

    struct OmittingTranslator;

    impl Translator for OmittingTranslator {
        fn extract_words(&self, _text: &str) -> Result<Vec<String>, TranslateError> {
            Ok(vec!["the".into()])
        }

        fn render_word(&self, _token: &str) -> Result<String, TranslateError> {
            Ok("there is it".into())
        }
    }

    /// T1: Input and output fail-closed no-added-content guards (`D146`, `D258`, `D259`).
    #[test]
    fn t1_no_added_content_guards_accept_grounded_tokens_and_reject_hallucinations() {
        assert!(
            CLOSED_CLASS.windows(2).all(|w| w[0] < w[1]),
            "CLOSED_CLASS must stay strictly sorted for binary_search"
        );

        let lex = LexicalTranslator::with_template("look, there is {word}!");
        assert_eq!(
            translate_in(&lex, "Look at the food and the wall!").unwrap(),
            vec!["food".to_string(), "wall".to_string()]
        );
        assert!(translate_in(&lex, "Look over there!").unwrap().is_empty());
        assert_eq!(translate_out(&lex, "food").unwrap(), "look, there is food!");

        // Adversarial hallucinating translator fails closed in both directions.
        assert!(matches!(
            translate_in(&HallucinatingTranslator, "Look at the food!"),
            Err(TranslateError::AddedContent { .. })
        ));
        assert!(matches!(
            translate_out(&HallucinatingTranslator, "food"),
            Err(TranslateError::AddedContent { .. })
        ));
        assert!(matches!(
            translate_in(&OmittingTranslator, "Look at the food!"),
            Err(TranslateError::AddedContent { .. })
        ));
        assert!(matches!(
            translate_out(&OmittingTranslator, "food"),
            Err(TranslateError::AddedContent { .. })
        ));
    }

    fn spatial_comp_and_prod(
        session: &TalkSession,
        vocab: &[Word; CATEGORIES],
        w2_views: &[[Cell; 9]],
        seed: u64,
    ) -> (f64, f64) {
        let gs = session.gaze_settings();
        let mut rng = Rng::new(seed ^ 0x5432_1111);
        let mut comp_cats = [None; CATEGORIES];
        let mut prod_cats = [None; CATEGORIES];

        for k in 0..CATEGORIES {
            let mut comp_hits = 0.0;
            let mut comp_n = 0usize;
            let mut prod_hits = 0usize;
            let mut prod_n = 0usize;
            for view in w2_views {
                let card_cats: [usize; 4] = Dir::ALL.map(|d| {
                    cell_category(view[((d.delta().1 + 1) * 3 + d.delta().0 + 1) as usize])
                });
                let targets: Vec<usize> = (0..4).filter(|&di| card_cats[di] == k).collect();
                let distracts: Vec<usize> = (0..4).filter(|&di| card_cats[di] != k).collect();
                if !targets.is_empty() && !distracts.is_empty() {
                    let dt = targets[rng.below(targets.len())];
                    let dd = distracts[rng.below(distracts.len())];
                    let ht = session.net().hidden(&foveated_input(
                        view,
                        Dir::ALL[dt].delta(),
                        gs.focus,
                        gs.surround,
                    ));
                    let hd = session.net().hidden(&foveated_input(
                        view,
                        Dir::ALL[dd].delta(),
                        gs.focus,
                        gs.surround,
                    ));
                    let ct = session.concepts().nearest(&ht).unwrap_or(0);
                    let cd = session.concepts().nearest(&hd).unwrap_or(0);
                    let a = session.words().match_concept(vocab[k], ct);
                    let b = session.words().match_concept(vocab[k], cd);
                    comp_hits += if (a - b).abs() <= 1e-12 {
                        0.5
                    } else if a > b {
                        1.0
                    } else {
                        0.0
                    };
                    comp_n += 1;
                }

                let (g_slot, _) = gaze_index(view);
                if cell_category(view[g_slot]) == k {
                    let hf = session.net().hidden(&foveated_input(
                        view,
                        Observation::view_delta(g_slot),
                        gs.focus,
                        gs.surround,
                    ));
                    let cf = session.concepts().nearest(&hf).unwrap_or(0);
                    if session.words().produce_concept(cf) == Some(vocab[k]) {
                        prod_hits += 1;
                    }
                    prod_n += 1;
                }
            }
            if comp_n > 0 {
                comp_cats[k] = Some(comp_hits / comp_n as f64);
            }
            if prod_n > 0 {
                prod_cats[k] = Some(prod_hits as f64 / prod_n as f64);
            }
        }
        let mean_opt = |xs: &[Option<f64>; CATEGORIES]| {
            let (s, n) = xs
                .iter()
                .flatten()
                .fold((0.0, 0usize), |(s, n), &v| (s + v, n + 1));
            if n > 0 { s / n as f64 } else { 0.0 }
        };
        (mean_opt(&comp_cats), mean_opt(&prod_cats))
    }

    /// T2 & T3: Stateless two-translator swap (`D239`) + `Words::zero_all()` leak
    /// control + `ScriptedPerson` vs `Translator + WordTable` `f64::to_bits` parity (`D147`).
    #[test]
    fn t2_t3_stateless_translator_swap_and_scripted_parity_hold_bit_for_bit() {
        let seed = 101u64;
        let first = 600usize;
        let new_steps = 300usize;

        // 1. Run pure-Rust ScriptedPerson (zero LLM in loop) across World 1 -> World 2.
        let mut scripted_session = TalkSession::new(seed, Dials::default()).unwrap();
        let mut scripted_person = ScriptedPerson::new(seed, gaze::Settings::PINNED.uniform_rate);
        let scripted_vocab = scripted_person.vocabulary();
        let mut w1_utts: Vec<Option<Word>> = Vec::with_capacity(first);
        let mut w1_cats: Vec<Option<usize>> = Vec::with_capacity(first);
        for _ in 0..first {
            let obs = scripted_session.sim().observe();
            let decided = scripted_person.decide_speech(&obs.view);
            w1_cats.push(decided.map(|(c, _)| c));
            w1_utts.push(decided.map(|(_, w)| w));
            let mut one = OneStepWord(decided.map(|(_, w)| w));
            scripted_session.step_with(&mut one).unwrap();
        }
        scripted_session.switch_world(seed + 10_000).unwrap();
        let mut w2_views = Vec::with_capacity(new_steps);
        let mut w2_utts: Vec<Option<Word>> = Vec::with_capacity(new_steps);
        let mut w2_cats: Vec<Option<usize>> = Vec::with_capacity(new_steps);
        for _ in 0..new_steps {
            let obs = scripted_session.sim().observe();
            w2_views.push(obs.view);
            let decided = scripted_person.decide_speech(&obs.view);
            w2_cats.push(decided.map(|(c, _)| c));
            w2_utts.push(decided.map(|(_, w)| w));
            let mut one = OneStepWord(decided.map(|(_, w)| w));
            scripted_session.step_with(&mut one).unwrap();
        }
        let (scripted_comp, scripted_prod) =
            spatial_comp_and_prod(&scripted_session, &scripted_vocab, &w2_views, seed);

        // Paired RandomPerson control on the exact same life.
        let mut rnd_session = TalkSession::new(seed, Dials::default()).unwrap();
        let mut rnd_person = RandomPerson::from_utterances(seed, w1_utts, w2_utts);
        rnd_session.run_steps(&mut rnd_person, first).unwrap();
        rnd_session.switch_world(seed + 10_000).unwrap();
        rnd_session.run_steps(&mut rnd_person, new_steps).unwrap();
        let (rnd_comp, _) = spatial_comp_and_prod(&rnd_session, &scripted_vocab, &w2_views, seed);
        assert!(
            scripted_comp > 0.85 && scripted_comp > rnd_comp + 0.20,
            "honest {scripted_comp} vs random {rnd_comp}"
        );

        // 2. Teach the exact same steps through stateless Translator A ("Look at the <cat>!")
        //    + LivePerson + harness WordTable (`T3` parity).
        let phrases_a = [
            "Look at the food!",
            "That is a wall.",
            "Watch out for the hazard!",
            "Here is empty.",
        ];
        let mut w1_script = String::new();
        for c in &w1_cats {
            match c {
                Some(cat) => {
                    w1_script.push_str(phrases_a[*cat]);
                    w1_script.push('\n');
                }
                None => w1_script.push_str(":step\n"),
            }
        }
        w1_script.push_str(&format!(":world {}\n", seed + 10_000));
        for c in &w2_cats {
            match c {
                Some(cat) => {
                    w1_script.push_str(phrases_a[*cat]);
                    w1_script.push('\n');
                }
                None => w1_script.push_str(":step\n"),
            }
        }

        let translator_a = LexicalTranslator::with_template("there is {word}");
        let mut table = WordTable::new();
        let mut live_session = TalkSession::new(seed, Dials::default()).unwrap();
        {
            let mut live_person = LivePerson::new(
                Cursor::new(w1_script.into_bytes()),
                &translator_a,
                &mut table,
            );
            let ran = live_session
                .run_steps(&mut live_person, first + new_steps)
                .unwrap();
            assert_eq!(ran, first + new_steps);
        }

        // Drop Translator A completely; construct a brand-new stateless Translator B
        // with different phrasing/template and zero shared state (`D239` swap test!).
        drop(translator_a);
        let translator_b = LexicalTranslator::with_template("it is {word}");
        let query_phrases_b = [
            "please find food",
            "walk toward wall",
            "where is hazard",
            "go to empty",
        ];
        let swapped_vocab: [Word; CATEGORIES] = std::array::from_fn(|k| {
            let toks = translate_in(&translator_b, query_phrases_b[k]).unwrap();
            assert_eq!(toks, vec![CATEGORY_TOKENS[k].to_string()]);
            table.lookup(&toks[0]).expect("taught in World 1/2")
        });

        // T3 parity: Translator + WordTable scores match ScriptedPerson bit-for-bit!
        let (swapped_comp, swapped_prod) =
            spatial_comp_and_prod(&live_session, &swapped_vocab, &w2_views, seed);
        assert_eq!(swapped_comp.to_bits(), scripted_comp.to_bits());
        assert_eq!(swapped_prod.to_bits(), scripted_prod.to_bits());

        // Outgoing phrase via swapped Translator B uses B's template and passes D146 guard.
        let tok0 = table.token(swapped_vocab[CAT_FOOD]).unwrap();
        assert_eq!(translate_out(&translator_b, tok0).unwrap(), "it is food");

        // T2 leak control (`D239`): zeroing all word links with Translator B still in place
        // drops comprehension to 0.50 chance and production to None / uniform chance.
        live_session.words_mut().zero_all();
        let (leak_comp, leak_prod) =
            spatial_comp_and_prod(&live_session, &swapped_vocab, &w2_views, seed);
        assert!(
            (leak_comp - 0.50).abs() <= 1e-12,
            "swapped leak control comprehension must hit 0.50 chance, got {leak_comp}"
        );
        assert_eq!(leak_prod, 0.0);
    }

    struct OneStepWord(Option<Word>);

    impl Person for OneStepWord {
        fn before_step(
            &mut self,
            _step: u64,
            _sim: &Sim,
            _obs: &Observation,
        ) -> Result<Vec<PersonEvent>, TalkError> {
            Ok(self
                .0
                .take()
                .map(|word| PersonEvent::Utterance {
                    target: Target::Gaze,
                    word,
                    token: None,
                    text: None,
                })
                .into_iter()
                .collect())
        }
    }

    /// T4: Multi-turn live session transcript logs changed links only and replays
    /// bit-for-bit (`f64::to_bits`) without invoking any `Translator` (`Q90`, `D258`, `D259`).
    #[test]
    fn t4_live_session_replays_bit_for_bit_without_translator_and_logs_changed_links_only() {
        let script = "\
Look at the food!
:step 15
:at 0 -1 That is a wall.
:here see food
:dial curiosity 0.25
:dial basal_cost 12
:step 12
:feed
:soothe
:ask
:world 10101
Watch the hazard!
:step 10
:quit
";
        let translator = LexicalTranslator::with_template("there is {word}");
        let mut table = WordTable::new();
        let mut live = TalkSession::new(101, Dials::default()).unwrap();
        {
            let mut person =
                LivePerson::new(Cursor::new(script.as_bytes()), &translator, &mut table);
            live.run_steps(&mut person, 500).unwrap();
        }
        assert!(live.step() > 30);

        // Verify changed-only links contract: silent steps and unpointed `:here`
        // comprehension queries (`D260`, `D261`, `D275`) mutate zero `Words` weights,
        // so only the 3 pointed teaching utterances emit `Links` records.
        let link_records: Vec<_> = live
            .records()
            .iter()
            .filter_map(|r| match r {
                TranscriptRecord::Links { step, w2c, c2w } => Some((*step, w2c.len(), c2w.len())),
                _ => None,
            })
            .collect();
        assert_eq!(
            link_records.len(),
            3,
            "expected Links records only on the 3 pointed teaching steps, got {link_records:?}"
        );
        assert!(
            link_records.iter().all(|&(_, w, c)| w > 0 || c > 0),
            "every Links record must hold >= 1 changed weight"
        );

        // Write transcript to disk and replay with ZERO Translator attached!
        let path = std::env::temp_dir().join(format!(
            "apprentice_talk_replay_{}.jsonl",
            std::process::id()
        ));
        live.write_transcript(&path).unwrap();
        let replayed = replay_session(&path).unwrap();
        let _ = fs::remove_file(&path);

        assert!(
            live.matches_mind_bits(&replayed),
            "replayed session must rebuild Sim, E3Mind, Net, Concepts, and Words bit-for-bit"
        );
    }

    /// T6: Live `TalkSession` (`E3Mind`, `D275`) executes E1 in-view directional
    /// comprehension and E3 out-of-view remembered-food navigation on `:here <text>`
    /// queries (including after a `D239` translator swap) and replays bit-for-bit.
    #[test]
    fn t6_live_talk_session_executes_e1_orienting_e3_map_navigation_and_replays_bit_for_bit() {
        let seed = 101u64;
        let translator_a = LexicalTranslator::with_template("there is {word}");
        let translator_b = LexicalTranslator::with_template("it is {word}");
        let mut table = WordTable::new();
        let mut session = TalkSession::with_full_settings(
            seed,
            seed,
            crate::life::bushes(),
            Dials::default(),
            TalkSettings::PINNED,
        )
        .unwrap();

        let phrases_a = [
            "Look at the food!",
            "That is a wall.",
            "Watch out for the hazard!",
            "Here is empty.",
        ];
        let mut scripted = ScriptedPerson::new(seed, gaze::Settings::PINNED.uniform_rate);
        let mut teach_lines = String::new();
        for _ in 0..800 {
            let obs = session.sim().observe();
            let line = match scripted.decide_speech(&obs.view) {
                Some((cat, _)) => phrases_a[cat],
                None => ":step",
            };
            teach_lines.clear();
            teach_lines.push_str(line);
            teach_lines.push('\n');
            let mut p = LivePerson::new(
                Cursor::new(teach_lines.as_bytes()),
                &translator_a,
                &mut table,
            );
            session.step_with(&mut p).unwrap();
        }

        // 1. Live E1 directional comprehension through swapped Translator B (`:here`).
        let food_w = table
            .lookup(&translate_in(&translator_b, "please go to the food").unwrap()[0])
            .unwrap();
        let empty_w = table
            .lookup(&translate_in(&translator_b, "now walk toward empty").unwrap()[0])
            .unwrap();

        let mut view = [Cell::Wall; 9];
        view[Observation::CENTER] = Cell::Empty;
        view[1] = Cell::Food; // North
        view[7] = Cell::Empty; // South
        let probe_obs = Observation {
            view,
            energy: 80,
            offset: Pos { x: 500, y: 500 },
            warmth: 0,
        };
        let mut m_food = session.mind().clone();
        m_food.new_world();
        // Seed 1 known belief so E3Mind's `has_known` gate is active as in live sessions.
        let _ = m_food.act(&Observation {
            view: [Cell::Empty; 9],
            energy: 80,
            offset: Pos { x: 480, y: 480 },
            warmth: 0,
        });
        let mut m_empty = m_food.clone();
        m_food.hear_target(
            Target::Here,
            Said {
                voice: TEACHER_VOICE,
                word: food_w,
            },
        );
        m_empty.hear_target(
            Target::Here,
            Said {
                voice: TEACHER_VOICE,
                word: empty_w,
            },
        );
        assert_eq!(m_food.act(&probe_obs), Action::Move(Dir::North));
        assert_eq!(m_empty.act(&probe_obs), Action::Move(Dir::South));

        // 2. Live E3 out-of-view remembered-food navigation in `TalkSession` (`D275`):
        //    advance until food is out of view (`!obs.view.contains(&Cell::Food)`) while
        //    remembered on `Memory`'s map with positive `map_bonuses_for(food_w, 1.0)` and
        //    compare `:here please go to the food` (via swapped Translator B) against silent
        //    `:step 40` on cloned live sessions.
        let reach_food_steps = |s: &mut TalkSession, tbl_ref: &WordTable, script: &[u8]| -> usize {
            let mut tbl = tbl_ref.clone();
            let mut p = LivePerson::new(Cursor::new(script), &translator_b, &mut tbl);
            let mut steps = 0usize;
            for k in 1..=40usize {
                steps = k;
                if !s.step_with(&mut p).unwrap() {
                    break;
                }
                let last = s.records().last().unwrap();
                let slept = matches!(last, TranscriptRecord::Step { slept: true, .. });
                let ate = matches!(
                    last,
                    TranscriptRecord::Step {
                        event: Event::Ate,
                        slept: false,
                        ..
                    }
                );
                if !slept && (ate || s.sim().observe().here() == Cell::Food) {
                    return k;
                }
            }
            steps.max(40)
        };
        let mut found_e3_advantage = false;
        for _ in 0..300 {
            let obs = session.sim().observe();
            if !obs.view.contains(&Cell::Food)
                && !session.mind().map_bonuses_for(food_w, 1.0).is_empty()
            {
                let mut silent_s = session.clone();
                let mut guided_s = session.clone();
                let silent_steps = reach_food_steps(&mut silent_s, &table, b":step 40\n:quit\n");
                let guided_steps = reach_food_steps(
                    &mut guided_s,
                    &table,
                    b":here please go to the food\n:step 39\n:quit\n",
                );
                if guided_steps < silent_steps {
                    found_e3_advantage = true;
                    break;
                }
            }
            let line = match scripted.decide_speech(&obs.view) {
                Some((cat, _)) => phrases_a[cat],
                None => ":step",
            };
            teach_lines.clear();
            teach_lines.push_str(line);
            teach_lines.push('\n');
            let mut p = LivePerson::new(
                Cursor::new(teach_lines.as_bytes()),
                &translator_a,
                &mut table,
            );
            session.step_with(&mut p).unwrap();
        }
        assert!(
            found_e3_advantage,
            "expected live E3 `:here please go to the food` to reach remembered out-of-view food faster than silent `:step 40`"
        );

        // 3. Live `:here` query in `TalkSession` sets `active_goal` with zero `Links` mutation,
        //    and `replay_session` (plus v1 header deserialization) rebuilds `E3Mind` bit-for-bit.
        let links_before = session
            .records()
            .iter()
            .filter(|r| matches!(r, TranscriptRecord::Links { .. }))
            .count();
        {
            let mut p = LivePerson::new(
                Cursor::new(b":here please go to the food\n:step 2\n:quit\n"),
                &translator_b,
                &mut table,
            );
            session.run_steps(&mut p, 10).unwrap();
        }
        let links_after = session
            .records()
            .iter()
            .filter(|r| matches!(r, TranscriptRecord::Links { .. }))
            .count();
        assert_eq!(
            links_before, links_after,
            ":here query must not mutate Words links"
        );

        let mut jsonl = String::new();
        for rec in session.records() {
            jsonl.push_str(&serde_json::to_string(rec).unwrap());
            jsonl.push('\n');
        }
        let replayed = replay_transcript_str(&jsonl).unwrap();
        assert!(session.matches_mind_bits(&replayed));

        // Verify backwards-compatible v1 header (without `e1`/`e3` keys) deserializes cleanly.
        let v1_header = r#"{"kind":"header","version":1,"seed":101,"world_seed":101,"dials":{},"concepts":{"recruit":2.0,"cap":80},"words":{"rate":0.05,"decay":0.0,"contrast":1.0},"gaze":{"uniform_rate":0.25,"focus":3.0,"surround":0.0}}"#;
        let parsed: TranscriptRecord = serde_json::from_str(v1_header).unwrap();
        assert!(matches!(parsed, TranscriptRecord::Header { .. }));
    }

    /// T7: `:say` (`PersonEvent::PromptSay`, `D280`, `D287`) triggers behavioural
    /// `Action::Say(Word)` -> `Event::Said`, renders outbound via `translate_out`,
    /// and replays bit-for-bit in `replay_session` with **zero `Translator`** (`Q90`).
    #[test]
    fn t7_e2_prompt_say_emits_action_say_phrases_outbound_and_replays_without_translator() {
        let translator = LexicalTranslator::with_template("i see {word}");
        let mut table = WordTable::new();
        let mut session = TalkSession::new(101, Dials::default()).unwrap();

        let script = "\
Look at the food!
:step 4
That is a wall.
:step 4
:say
:step 2
:say
:quit
";
        {
            let mut person =
                LivePerson::new(Cursor::new(script.as_bytes()), &translator, &mut table);
            session.run_steps(&mut person, 100).unwrap();
        }

        let prompt_count = session
            .records()
            .iter()
            .filter(|r| matches!(r, TranscriptRecord::Prompt { .. }))
            .count();
        assert_eq!(prompt_count, 2);

        let said_steps: Vec<(u64, Word)> = session
            .records()
            .iter()
            .filter_map(|r| match r {
                TranscriptRecord::Step {
                    step,
                    action: Action::Say(w),
                    event: Event::Said,
                    ..
                } => Some((*step, *w)),
                _ => None,
            })
            .collect();
        assert_eq!(said_steps.len(), 2, "expected 2 Action::Say steps");

        let rendered: Vec<&str> = session
            .ask_log()
            .iter()
            .filter_map(Option::as_deref)
            .collect();
        assert_eq!(rendered.len(), 2);
        for phrase in &rendered {
            assert!(
                *phrase == "i see food" || *phrase == "i see wall",
                "unexpected outbound phrase: {phrase:?}"
            );
        }

        let mut jsonl = String::new();
        for rec in session.records() {
            jsonl.push_str(&serde_json::to_string(rec).unwrap());
            jsonl.push('\n');
        }
        let replayed = replay_transcript_str(&jsonl).unwrap();
        let replayed_said_steps: Vec<(u64, Word)> = replayed
            .records()
            .iter()
            .filter_map(|r| match r {
                TranscriptRecord::Step {
                    step,
                    action: Action::Say(w),
                    event: Event::Said,
                    ..
                } => Some((*step, *w)),
                _ => None,
            })
            .collect();
        assert_eq!(replayed_said_steps, said_steps);
        assert!(
            session.matches_mind_bits(&replayed),
            "replay_session must rebuild Action::Say steps and all mind bits with zero Translator"
        );
    }

    /// A nonzero `spontaneous_rate` speaks with no `:say`, and replays bit-for-bit.
    #[test]
    fn e2_spontaneous_rate_speaks_unprompted_and_replays() {
        let translator = LexicalTranslator::with_template("i see {word}");
        let mut table = WordTable::new();
        let settings = TalkSettings {
            e2: e2::Settings {
                spontaneous_rate: 1.0,
                say_urge: 10.0,
            },
            ..TalkSettings::PINNED
        };
        let mut session = TalkSession::with_full_settings(
            101,
            101,
            Config::default(),
            Dials::default(),
            settings,
        )
        .unwrap();
        let script = "Look at the food!\n:step 4\n:quit\n";
        let mut person = LivePerson::new(Cursor::new(script.as_bytes()), &translator, &mut table);
        session.run_steps(&mut person, 100).unwrap();

        let spoke = session.records().iter().any(|r| {
            matches!(
                r,
                TranscriptRecord::Step {
                    action: Action::Say(_),
                    ..
                }
            )
        });
        assert!(spoke, "no unprompted Action::Say");

        let mut jsonl = String::new();
        for rec in session.records() {
            jsonl.push_str(&serde_json::to_string(rec).unwrap());
            jsonl.push('\n');
        }
        let replayed = replay_transcript_str(&jsonl).unwrap();
        assert!(session.matches_mind_bits(&replayed));
    }

    #[test]
    fn t8_task_remedies_replay_without_translator() {
        let mut session = TalkSession::with_full_settings(
            101,
            101,
            Config::default(),
            Dials::default(),
            TalkSettings {
                e4: E4Config { enabled: true },
                ..Default::default()
            },
        )
        .unwrap();
        let translator = LexicalTranslator::new();
        let mut table = WordTable::new();
        let mut teacher = ScriptedPerson::new(101, gaze::Settings::PINNED.uniform_rate);
        for _ in 0..400 {
            let line = teacher
                .decide_speech(&session.sim().observe().view)
                .map_or(":step", |(cat, _)| CATEGORY_TOKENS[cat]);
            session
                .step_with(&mut LivePerson::new(
                    line.as_bytes(),
                    &translator,
                    &mut table,
                ))
                .unwrap();
        }
        let script = ":here food\n:feed\n:here wall\n:soothe\n";
        let script = format!("{}:quit\n", script.repeat(5));
        let mut person = LivePerson::new(script.as_bytes(), &translator, &mut table);
        session.run_steps(&mut person, 21).unwrap();
        assert_ne!(
            session.learner().tasks.gain(),
            crate::e4::State::default().gain()
        );
        assert_eq!(
            session
                .records()
                .iter()
                .filter(|r| matches!(r, TranscriptRecord::Remedy { .. }))
                .count(),
            10
        );
        let log = session
            .records()
            .iter()
            .map(|r| serde_json::to_string(r).unwrap())
            .collect::<Vec<_>>()
            .join("\n");
        let replayed = replay_transcript_str(&log).unwrap();
        assert!(session.matches_mind_bits(&replayed));
    }
}
