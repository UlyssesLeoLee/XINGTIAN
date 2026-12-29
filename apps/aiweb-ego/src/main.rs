//! Phase 11 Ego 对标功能 + 美式卡通真 3D：独立有头桌面二进制。
//!
//! 纯 Rust std、零第三方 crate、不依赖 `aiweb-core`，不与无头内核共享进程或会话状态。
//! 不是真实浏览器 / DOM / JS / 布局 / 渲染 / OS 沙箱 / 安全验收；
//! 仅做确定性进程内夹具语义参照与真 3D 卡通展示层。

pub mod contract;
pub mod ego;
pub mod render3d;
pub mod win32;
pub mod window;

const HELP_TEXT: &str = "\
EGO-STYLE CARTOON 3D (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox
Usage: aiweb-ego [--mode headed|headless] [--space <id>] [--probe] [--help|-h]
  --mode headed     launch the standalone fixture desktop window (default)
  --mode headless   refused: use aiweb-console or aiwebctl instead
  --space <id>      initial deterministic Space id (space-alpha..space-delta)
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
    pub space: Option<String>,
    pub probe: bool,
    pub help: bool,
}

pub fn parse_cli(args: &[String]) -> Result<Cli, (&'static str, String)> {
    let mut cli = Cli {
        mode: Mode::Headed,
        space: None,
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
            "--space" => {
                let value = args.get(i + 1).ok_or((
                    contract::INVALID_ARGUMENTS,
                    "missing value for --space".to_string(),
                ))?;
                cli.space = Some(value.clone());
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
    let mut fixture = match ego::EgoFixture::new(cli.space.as_deref()) {
        Ok(fixture) => fixture,
        Err(code) => {
            eprintln!("{}: {}", code, cli.space.unwrap_or_default());
            return 2;
        }
    };
    match window::run(&mut fixture) {
        Ok(()) => 0,
        Err(code) => {
            eprintln!("{code}: {code}");
            3
        }
    }
}

#[allow(dead_code)]
fn main() {
    std::process::exit(run_cli(&std::env::args().collect::<Vec<_>>()));
}

#[cfg(test)]
mod unit_main_cli {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        std::iter::once("aiweb-ego")
            .chain(items.iter().copied())
            .map(String::from)
            .collect()
    }

    #[test]
    fn unit_main_parse_cli_valid_combinations() {
        let cli = parse_cli(&argv(&[])).expect("defaults");
        assert_eq!(cli.mode, Mode::Headed);
        assert_eq!(cli.space, None);
        assert!(!cli.probe && !cli.help);

        let cli = parse_cli(&argv(&[
            "--mode",
            "headed",
            "--space",
            "space-beta",
            "--probe",
        ]))
        .expect("headed probe");
        assert_eq!(cli.mode, Mode::Headed);
        assert_eq!(cli.space.as_deref(), Some("space-beta"));
        assert!(cli.probe);

        let cli = parse_cli(&argv(&["--mode", "headless", "-h"])).expect("headless help");
        assert_eq!(cli.mode, Mode::Headless);
        assert!(cli.help);
    }

    #[test]
    fn unit_main_parse_cli_rejects_invalid_arguments() {
        for bad in [
            vec!["--bogus"],
            vec!["--mode"],
            vec!["--mode", "other"],
            vec!["--space"],
            vec!["--space=space-beta"],
        ] {
            assert_eq!(
                parse_cli(&argv(&bad)).err().map(|(code, _)| code),
                Some(contract::INVALID_ARGUMENTS),
                "accepted {bad:?}"
            );
        }
    }

    #[test]
    fn unit_main_run_cli_probe_refusal_and_unknown_space() {
        assert_eq!(run_cli(&argv(&["--help"])), 0);
        assert_eq!(run_cli(&argv(&["--probe"])), 0);
        assert_eq!(run_cli(&argv(&["--mode", "headless"])), 2);
        assert_eq!(run_cli(&argv(&["--mode", "headless", "--probe"])), 2);
        assert_eq!(run_cli(&argv(&["--space", "bad"])), 2);
        #[cfg(not(windows))]
        assert_eq!(run_cli(&argv(&[])), 3);
    }
}
