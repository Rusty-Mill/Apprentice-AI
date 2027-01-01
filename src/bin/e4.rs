//! D290 tuning grid. Only spent seeds 101–110 are available.
use apprentice::{
    e4::{self, Row},
    talk::LexicalTranslator,
};

fn main() {
    if std::env::args().skip(1).eq(["--guards"]) {
        for seed in 101..=110 {
            let (off, delta, identity) = e4::guards(seed).unwrap();
            println!("guard {seed} default {off} silent delta {delta:+} identity {identity}");
        }
        return;
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let gain = match args.as_slice() {
        [] => None,
        [flag, value] if flag == "--gain" => value.parse::<f64>().ok(),
        _ => None,
    };
    if !args.is_empty() && !gain.is_some_and(|g| e4::GRID.contains(&g)) {
        eprintln!("usage: e4 [--guards | --gain 0.1|0.5|1.0] (spent 101-110 only)");
        std::process::exit(2);
    }
    let mut best = (f64::NEG_INFINITY, 0.);
    for base in e4::GRID {
        if gain.is_some_and(|g| g != base) {
            continue;
        }
        let jobs: Vec<_> = (101..=110)
            .map(|seed| {
                std::thread::spawn(move || {
                    let row = e4::inspect(
                        seed,
                        base,
                        &LexicalTranslator::new(),
                        &LexicalTranslator::with_template("i see {word}"),
                    )
                    .unwrap();
                    (seed, row)
                })
            })
            .collect();
        let rows: Vec<_> = jobs
            .into_iter()
            .map(|j| {
                let (seed, r) = j.join().unwrap();
                println!("{base} {seed} {r:?}");
                r
            })
            .collect();
        let avg = |f: fn(&Row) -> f64| rows.iter().map(f).sum::<f64>() / rows.len() as f64;
        let a = avg(|r| r.m1a);
        let b = avg(|r| r.m1b);
        let c = avg(|r| r.m1c);
        let frozen = avg(|r| r.frozen);
        let score = (a - 0.70).min(b - 0.20).min(c).min(frozen - 0.15);
        if score > best.0 {
            best = (score, base);
        }
        let rates: [f64; 3] =
            std::array::from_fn(|i| rows.iter().map(|r| r.rates[i]).sum::<f64>() / 10.);
        let steps: [Option<f64>; 3] = std::array::from_fn(|i| {
            let hits: usize = rows.iter().map(|r| r.hits[i]).sum();
            (hits > 0).then(|| rows.iter().map(|r| r.steps[i]).sum::<usize>() as f64 / hits as f64)
        });
        println!(
            "grid {base} rates {rates:?} steps {steps:?} M1 {a:.4} {b:.4} {c:.4} M2 {:.4} leak passes {} M3 {frozen:.4} M4 {} M5 {:+.2} silent equal {} identity {} score {score:.4}",
            avg(|r| r.swap),
            rows.iter().filter(|r| r.leak <= 0.10).count(),
            rows.iter().filter(|r| r.checks).count(),
            avg(|r| r.sleeps as f64),
            rows.iter().filter(|r| r.silent_delta == 0).count(),
            rows.iter().filter(|r| r.default_identity).count()
        );
    }
    if gain.is_none() {
        println!("Spent-seed pick {} (score {:.4})", best.1, best.0);
    }
}
