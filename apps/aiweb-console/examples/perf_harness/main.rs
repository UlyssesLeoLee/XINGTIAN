//! P18-06 pure-`std` layered performance and stability harness (`perf_harness`).
//!
//! Examples:
//!   cargo run -p aiweb-console --example perf_harness --offline -- --rounds 5 --json-out out.json
//!   cargo run -p aiweb-console --example perf_harness --offline -- --soak-secs 120 --out soak.json

mod fixture;
mod scenarios;
mod soak;

use std::fs;
use std::process::ExitCode;

use aiweb_console::headless_json::{field, JsonValue};
use aiweb_console::perf_stats::{
    SeededRng, EVIDENCE_BOUNDARY, TASK_SET_CANONICAL_DEFINITION, TASK_SET_SHA256,
};

struct Config {
    scenario: String,
    rounds: usize,
    seed: u64,
    json_out: Option<String>,
    soak_secs: u64,
    out: Option<String>,
    admission_permits: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            scenario: "all".to_string(),
            rounds: 5,
            seed: 20_261_231,
            json_out: None,
            soak_secs: 0,
            out: None,
            admission_permits: 16,
        }
    }
}

fn parse_config() -> Result<Option<Config>, String> {
    let mut cfg = Config::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--scenario" => {
                cfg.scenario = args.next().ok_or("--scenario requires a value")?;
            }
            "--rounds" => {
                let raw = args.next().ok_or("--rounds requires a value")?;
                let n: usize = raw
                    .parse()
                    .map_err(|_| format!("invalid --rounds '{raw}'"))?;
                cfg.rounds = n.max(1);
            }
            "--seed" => {
                let raw = args.next().ok_or("--seed requires a value")?;
                cfg.seed = raw.parse().map_err(|_| format!("invalid --seed '{raw}'"))?;
            }
            "--json-out" => {
                cfg.json_out = Some(args.next().ok_or("--json-out requires a path")?);
            }
            "--soak-secs" => {
                let raw = args.next().ok_or("--soak-secs requires seconds")?;
                cfg.soak_secs = raw
                    .parse()
                    .map_err(|_| format!("invalid --soak-secs '{raw}'"))?;
            }
            "--out" => {
                cfg.out = Some(args.next().ok_or("--out requires a path")?);
            }
            "--admission-permits" => {
                let raw = args
                    .next()
                    .ok_or("--admission-permits requires a positive integer")?;
                let n: usize = raw
                    .parse()
                    .map_err(|_| format!("invalid --admission-permits '{raw}'"))?;
                if n == 0 {
                    return Err("--admission-permits must be a positive integer >= 1".to_string());
                }
                cfg.admission_permits = n;
            }
            other => return Err(format!("unknown argument '{other}'")),
        }
    }
    if cfg.scenario != "all" && !scenarios::SCENARIO_NAMES.contains(&cfg.scenario.as_str()) {
        return Err(format!(
            "unknown --scenario '{}'; expected all or one of {:?}",
            cfg.scenario,
            scenarios::SCENARIO_NAMES
        ));
    }
    Ok(Some(cfg))
}

fn write_file(path: &str, content: &str) -> Result<(), String> {
    if let Some(parent) = std::path::Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("create_dir_all {parent:?}: {e}"))?;
        }
    }
    fs::write(path, content).map_err(|e| format!("write {path}: {e}"))
}

fn main() -> ExitCode {
    let cfg = match parse_config() {
        Ok(Some(c)) => c,
        Ok(None) => {
            println!(
                "perf_harness --scenario <all|l1_pool_nav_extract|l2_http_mixed|l3_long_short_mix|session_churn> \
                 --rounds <N>=5 --seed <u64>=20261231 --json-out <path> --soak-secs <N>=0 --out <soak_path> \
                 --admission-permits <N>=16 (overload admission A/B comparison permit count; other AdmissionConfig fields stay default)"
            );
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("perf_harness argument error: {e}");
            return ExitCode::from(2);
        }
    };

    let server = match fixture::FixtureServer::start() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("fixture server bind failed: {e}");
            return ExitCode::FAILURE;
        }
    };

    if cfg.soak_secs > 0 {
        let result = soak::run_soak(cfg.soak_secs, cfg.seed, &server.base_url);
        let text = result.to_json_string();
        let path = cfg.out.as_ref().or(cfg.json_out.as_ref());
        if let Some(p) = path {
            if let Err(e) = write_file(p, &text) {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        }
        println!("{text}");
        return ExitCode::SUCCESS;
    }

    let selected: Vec<&str> = if cfg.scenario == "all" {
        scenarios::SCENARIO_NAMES.to_vec()
    } else {
        vec![cfg.scenario.as_str()]
    };
    // Randomize execution order deterministically from the frozen seed.
    let mut rng = SeededRng::new(cfg.seed);
    let order = rng.shuffled_indices(selected.len());
    let ordered_names: Vec<&str> = order.iter().map(|&i| selected[i]).collect();
    let mut results = Vec::new();
    for name in &ordered_names {
        results.push(scenarios::run_named_scenario(
            name,
            &server.base_url,
            cfg.rounds,
            cfg.seed,
            TASK_SET_SHA256,
            cfg.admission_permits,
        ));
    }
    let root = JsonValue::Object(vec![
        field("schema_version", JsonValue::num_u64(1)),
        field("mode", JsonValue::str("benchmark")),
        field("evidence_boundary", JsonValue::str(EVIDENCE_BOUNDARY)),
        field(
            "note",
            JsonValue::str(
                "LOCAL_ENGINEERING_BENCHMARK_ONLY; NOT_FORMAL_ST_EVIDENCE; NOT_AC03_CHROMIUM_COMPARISON. Local calibration under shared host load.",
            ),
        ),
        field("loopback_only", JsonValue::Bool(true)),
        field("rounds", JsonValue::num_u64(cfg.rounds as u64)),
        field("seed", JsonValue::num_u64(cfg.seed)),
        field("prng_algorithm", JsonValue::str("splitmix64")),
        field("task_set_sha256", JsonValue::str(TASK_SET_SHA256)),
        field(
            "task_set_canonical_definition",
            JsonValue::str(TASK_SET_CANONICAL_DEFINITION),
        ),
        field(
            "execution_order",
            JsonValue::arr(ordered_names.iter().map(|n| JsonValue::str(*n)).collect()),
        ),
        field("scenarios", JsonValue::arr(results)),
    ]);
    let text = root.to_json_string();
    if let Some(p) = &cfg.json_out {
        if let Err(e) = write_file(p, &text) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    println!("{text}");
    ExitCode::SUCCESS
}
