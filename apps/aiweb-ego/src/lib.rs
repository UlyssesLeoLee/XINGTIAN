#![allow(dead_code)]
//! Phase 11 Ego 对标功能 + 美式卡通真 3D：独立有头桌面二进制。
//!
//! 纯 Rust std + workspace 内 `aiweb-core` 路径依赖，零第三方 crate。
//! P11 夹具模块原样保留作语义参照；P13 有头窗口通过 `workspace` / `scene3d` /
//! `browser_window` 驱动真实原生内核 `BrowserSession`（无 JS、无 TLS、默认仅回环/本地文件/about）。
//!
//! P17-03：本文件为 lib target（`aiweb_ego`）crate 根，承载纯模型/窗口/契约/主题模块声明、
//! CLI 解析与入口逻辑；`src/main.rs` 为薄二进制壳，仅调用 `aiweb_ego::run_cli`。

pub mod browser_window;
pub mod chrome_layout_rules;
pub mod contract;
pub mod ego;
pub mod render3d;
pub mod scene3d;
pub mod toon_chrome;
pub mod win32;
pub mod window;
pub mod window_input_rules;
pub mod workspace;

const HELP_TEXT: &str = "\
EGO-STYLE CARTOON 3D (fixture) | NOT headless kernel | NOT browser/DOM/JS/sandbox
Usage: aiweb-ego [--mode headed|headless] [--space <id>] [--url <url-or-path>|--open <path-or-url>] [--probe] [--help|-h]
  --mode headed     launch the native-kernel cartoon true 3D desktop browser (default)
  --url <target>    initial page URL or local file path (about:, file://, http:// loopback)
  --open <target>   alias for --url (last one wins)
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
    pub url: Option<String>,
    pub probe: bool,
    pub help: bool,
}

pub fn parse_cli(args: &[String]) -> Result<Cli, (&'static str, String)> {
    let mut cli = Cli {
        mode: Mode::Headed,
        space: None,
        url: None,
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
            "--url" | "--open" => {
                let flag = args[i].as_str();
                let value = args.get(i + 1).ok_or((
                    contract::INVALID_ARGUMENTS,
                    format!("missing value for {flag}"),
                ))?;
                cli.url = Some(value.clone());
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
    let mut workspace =
        match workspace::BrowserWorkspace::new(cli.space.as_deref(), cli.url.as_deref()) {
            Ok(workspace) => workspace,
            Err(err) => {
                eprintln!("{err}");
                return 2;
            }
        };
    match browser_window::run(&mut workspace) {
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
        assert_eq!(cli.url, None);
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
            vec!["--url"],
            vec!["--open"],
        ] {
            assert_eq!(
                parse_cli(&argv(&bad)).err().map(|(code, _)| code),
                Some(contract::INVALID_ARGUMENTS),
                "accepted {bad:?}"
            );
        }
    }

    #[test]
    fn unit_main_parse_cli_url_and_open_last_wins() {
        let cli = parse_cli(&argv(&["--url", "about:guide"])).expect("url");
        assert_eq!(cli.url.as_deref(), Some("about:guide"));
        let cli = parse_cli(&argv(&[
            "--url",
            "about:home",
            "--open",
            "./tests/fixtures/browser_site/index.html",
        ]))
        .expect("last wins");
        assert_eq!(
            cli.url.as_deref(),
            Some("./tests/fixtures/browser_site/index.html")
        );
        assert_eq!(
            run_cli(&argv(&["--mode", "headless", "--url", "about:home"])),
            2
        );
        assert_eq!(run_cli(&argv(&["--open"])), 2);
        assert_eq!(run_cli(&argv(&["--url"])), 2);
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
