//! Phase 10 有头 GUI 模式：独立桌面窗口夹具展示层。
//!
//! 纯 Rust std、零第三方 crate、不依赖 `aiweb-core`，不与无头内核共享进程或会话状态。
//! 不是真实浏览器 / DOM / JS / 布局 / 渲染 / OS 沙箱 / 网络安全验收。
//!
//! P17-03 / D-6 冻结定位：本 crate 为“冻结的 P10 fixture 展示薄壳”，保留 crate、
//! 二进制壳与 lib 薄壳，不投新功能、不删除、不并入 Ego crate。
//! 模块与 CLI 逻辑位于 `src/lib.rs`（`aiweb_headed` lib target），`src/main.rs` 为薄入口。

pub mod contract;
pub mod model;
pub mod win32;
pub mod window;

const HELP_TEXT: &str = "\
AIWEB Headed GUI (fixture only) | NOT headless kernel | NOT browser/DOM/JS/sandbox
Usage: aiweb-headed [--mode headed|headless] [--scenario <id>] [--probe] [--help|-h]
  --mode headed     launch the local fixture desktop window (default)
  --mode headless   refused: use aiweb-console or aiwebctl instead
  --scenario <id>   initial fixture presentation scenario id
  --probe           print the launch contract JSON to stdout and exit 0
  --help, -h        print this help and exit 0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Headed,
    Headless,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub mode: Mode,
    pub scenario: Option<String>,
    pub probe: bool,
    pub help: bool,
}

pub fn parse_cli(args: &[String]) -> Result<Cli, (&'static str, String)> {
    let mut cli = Cli {
        mode: Mode::Headed,
        scenario: None,
        probe: false,
        help: false,
    };
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                let value = args.get(i + 1).ok_or((
                    contract::INVALID_ARGUMENTS,
                    "missing value for --mode".to_string(),
                ))?;
                cli.mode = match value.as_str() {
                    "headed" => Mode::Headed,
                    "headless" => Mode::Headless,
                    other => {
                        return Err((
                            contract::INVALID_ARGUMENTS,
                            format!("invalid --mode value: {other}"),
                        ));
                    }
                };
                i += 2;
            }
            "--scenario" => {
                let value = args.get(i + 1).ok_or((
                    contract::INVALID_ARGUMENTS,
                    "missing value for --scenario".to_string(),
                ))?;
                cli.scenario = Some(value.clone());
                i += 2;
            }
            "--probe" => {
                cli.probe = true;
                i += 1;
            }
            "--help" | "-h" => {
                cli.help = true;
                i += 1;
            }
            other => {
                return Err((
                    contract::INVALID_ARGUMENTS,
                    format!("unknown argument: {other}"),
                ));
            }
        }
    }
    Ok(cli)
}

pub fn run_cli(args: &[String]) -> i32 {
    let cli = match parse_cli(args) {
        Ok(cli) => cli,
        Err((code, detail)) => {
            eprintln!("{code}: {detail}");
            return 2;
        }
    };
    if cli.mode == Mode::Headless {
        eprintln!(
            "{}: {}",
            contract::HEADLESS_MODE_REFUSED,
            contract::HEADLESS_MODE_REFUSED
        );
        return 2;
    }
    if cli.help {
        println!("{HELP_TEXT}");
        return 0;
    }
    if cli.probe {
        println!("{}", contract::launch_contract_json());
        return 0;
    }
    let mut session = match model::HeadedSession::new(cli.scenario.as_deref()) {
        Ok(session) => session,
        Err(code) => {
            eprintln!("{}: {}", code, cli.scenario.unwrap_or_default());
            return 2;
        }
    };
    match window::run(&mut session) {
        Ok(()) => 0,
        Err(code) => {
            eprintln!("{code}: {code}");
            3
        }
    }
}

#[cfg(test)]
mod unit_main_cli {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        std::iter::once("aiweb-headed")
            .chain(items.iter().copied())
            .map(String::from)
            .collect()
    }

    #[test]
    fn unit_main_parse_cli_valid_combinations() {
        let cli = parse_cli(&argv(&[])).expect("defaults");
        assert_eq!(cli.mode, Mode::Headed);
        assert_eq!(cli.scenario, None);
        assert!(!cli.probe && !cli.help);

        let cli = parse_cli(&argv(&[
            "--mode",
            "headed",
            "--scenario",
            "handoff",
            "--probe",
        ]))
        .expect("headed probe");
        assert_eq!(cli.mode, Mode::Headed);
        assert_eq!(cli.scenario.as_deref(), Some("handoff"));
        assert!(cli.probe);

        let cli = parse_cli(&argv(&["--mode", "headless", "-h"])).expect("headless help");
        assert_eq!(cli.mode, Mode::Headless);
        assert!(cli.help);
    }

    #[test]
    fn unit_main_parse_cli_rejects_unknown_and_missing_values() {
        assert_eq!(
            parse_cli(&argv(&["--bogus"])).err().map(|(code, _)| code),
            Some(contract::INVALID_ARGUMENTS)
        );
        assert_eq!(
            parse_cli(&argv(&["--mode"])).err().map(|(code, _)| code),
            Some(contract::INVALID_ARGUMENTS)
        );
        assert_eq!(
            parse_cli(&argv(&["--scenario"]))
                .err()
                .map(|(code, _)| code),
            Some(contract::INVALID_ARGUMENTS)
        );
        assert_eq!(
            parse_cli(&argv(&["--mode", "other"]))
                .err()
                .map(|(code, _)| code),
            Some(contract::INVALID_ARGUMENTS)
        );
    }

    #[test]
    fn unit_main_run_cli_probe_and_headless_refusal() {
        let help = run_cli(&argv(&["--help"]));
        assert_eq!(help, 0);
        let probe = run_cli(&argv(&["--probe"]));
        assert_eq!(probe, 0);
        let headless = run_cli(&argv(&["--mode", "headless", "--probe"]));
        assert_eq!(headless, 2);
        let unknown = run_cli(&argv(&["--scenario", "bad-id"]));
        assert_eq!(unknown, 2);
    }
}
