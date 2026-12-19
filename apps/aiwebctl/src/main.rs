use aiweb_core::action::FixturePage;
use aiweb_core::action_status::ActionStatus;
use aiweb_core::capabilities::{Support, CAPABILITIES};
use aiweb_core::capability_manifest::CapabilityManifest;
use aiweb_core::effects::{BusinessOutcome, Effect, EffectState};
use aiweb_core::state::{Dependency, Precondition};
use aiweb_core::task::{EffectClass, EffectsState, Task, TaskSpec};
use std::env;

fn help() {
    eprintln!(
        "AIWEB controlled fixture POC (not a browser).\n\
         Usage: aiwebctl <command>\n\
           capabilities   list raw support levels\n\
           manifest       structured capability discovery (IF-009)\n\
           demo           strict CAS single-dispatch demo\n\
           task-demo      task lifecycle + orthogonal effects_state (WP-2.04)\n\
           status-demo    ActionStatus wire contract (WP-3.06)"
    );
}

fn main() {
    let cmd = env::args().nth(1).unwrap_or_else(|| "help".into());
    match cmd.as_str() {
        "capabilities" => {
            for (name, status) in CAPABILITIES {
                let s = match status {
                    Support::PocFixtureOnly => "fixture_poc_only",
                    Support::Unsupported => "unsupported",
                };
                println!("{name}: {s}");
            }
        }
        "manifest" => {
            let m = CapabilityManifest::current();
            println!(
                "engine_id={} backend={} engine_version={} protocol_version={}",
                m.engine_id, m.backend, m.engine_version, m.protocol_version
            );
            println!(
                "supported={} unsupported={}",
                m.supported_count(),
                m.unsupported_count()
            );
            for e in &m.entries {
                println!(
                    "{}|{}|{}|{}|{}",
                    e.feature_id,
                    e.version,
                    e.behavior_level.as_str(),
                    e.oracle_test_id,
                    e.limitations
                );
            }
        }
        "demo" => {
            let page = FixturePage::new();
            page.insert("#query", "old");
            let s = page.snapshot();
            let p = Precondition {
                expected: s.version,
                read_footprint: vec![
                    Dependency::FormValue,
                    Dependency::DomTree,
                    Dependency::Policy,
                ],
            };
            page.fill_cas("#query", "agent-A", &p)
                .expect("first action");
            let second = page.fill_cas("#query", "agent-B", &p);
            println!(
                "native_fixture_demo={{first:accepted,second:{second:?},dispatch_count:{}}}",
                page.dispatch_count()
            );
        }
        "task-demo" => {
            let spec = TaskSpec {
                task_id: "task-01".into(),
                owner_agent: "agent-A".into(),
                priority: 5,
                idempotency_key: "key-01".into(),
                deadline: None,
                effect_class: EffectClass::SideEffect,
            };
            let mut t = Task::new(spec).expect("valid task");
            t.admit().expect("admit");
            t.mark_effects(EffectsState::Uncertain, false)
                .expect("uncertain effect");
            t.cancel().expect("cancel");
            let f = t.final_status();
            println!(
                "task_demo={{lifecycle:{:?},effects_state:{:?},retry_safe:{}}}",
                f.lifecycle, f.effects_state, f.retry_safe
            );
        }
        "status-demo" => {
            let effect = Effect {
                id: "e-1".into(),
                action_id: "act-1".into(),
                state: EffectState::ConfirmedTransport,
                business: BusinessOutcome::Unverified,
                attempts: 1,
            };
            let status = ActionStatus::from_effect(&effect, "aiweb-native").expect("status");
            println!("{}", status.to_json());
        }
        _ => {
            help();
            if cmd != "help" {
                std::process::exit(2);
            }
        }
    }
}
