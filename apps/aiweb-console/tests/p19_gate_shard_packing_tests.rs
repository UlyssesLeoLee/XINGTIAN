//! P19 gate performance read-only contract tests: exact-quota compile-unit
//! clustered shard packing, fast-linker env selection, and preflight invariants.
//!
//! These tests ONLY invoke `run_red_green_gate.py` via `--dry-run-plan` or load
//! it read-only with `importlib` (pure functions / `preflight_mutations` only).
//! They NEVER run a real mutation pass and NEVER write the red-green matrix.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::SystemTime;

use aiweb_console::headless_json::{parse_json, JsonValue};
use aiweb_console::headless_png::sha256_hex_bytes;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn matrix_path() -> PathBuf {
    repo_root().join("tests/results/red_green_matrix.json")
}

struct MatrixSnapshot {
    bytes: Vec<u8>,
    sha256: String,
    modified: SystemTime,
}

fn snapshot_matrix() -> MatrixSnapshot {
    let p = matrix_path();
    let bytes = fs::read(&p).expect("read existing red_green_matrix.json");
    let modified = fs::metadata(&p)
        .and_then(|m| m.modified())
        .expect("matrix mtime");
    let sha256 = sha256_hex_bytes(&bytes);
    MatrixSnapshot {
        bytes,
        sha256,
        modified,
    }
}

impl MatrixSnapshot {
    fn assert_unchanged(&self) {
        let now = snapshot_matrix();
        assert_eq!(self.sha256, now.sha256, "matrix SHA-256 changed");
        assert_eq!(self.bytes, now.bytes, "matrix bytes changed");
        assert_eq!(self.modified, now.modified, "matrix mtime changed");
    }
}

fn run_script(args: &[&str]) -> Output {
    for interpreter in ["python", "python3"] {
        let mut full_args = Vec::<OsString>::new();
        full_args.push(OsString::from("tests/scripts/run_red_green_gate.py"));
        for a in args {
            full_args.push(OsString::from(a));
        }
        match Command::new(interpreter)
            .args(&full_args)
            .current_dir(repo_root())
            .output()
        {
            Ok(out) => return out,
            Err(_) => continue,
        }
    }
    panic!("neither `python` nor `python3` could be spawned");
}

fn run_python(code: &str, envs: &[(&str, &str)]) -> Output {
    for interpreter in ["python", "python3"] {
        let mut cmd = Command::new(interpreter);
        cmd.arg("-c")
            .arg(code)
            .arg(repo_root().to_string_lossy().to_string())
            .current_dir(repo_root());
        for (k, v) in envs {
            cmd.env(k, v);
        }
        match cmd.output() {
            Ok(out) => return out,
            Err(_) => continue,
        }
    }
    panic!("neither `python` nor `python3` could be spawned");
}

fn parse_stdout_json(out: &Output) -> JsonValue {
    assert!(
        out.status.success(),
        "expected rc=0, got {:?}: stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let text = std::str::from_utf8(&out.stdout).expect("utf8 stdout");
    parse_json(text).expect("stdout is valid JSON")
}

#[test]
fn exact_quotas_full_partition_and_byte_determinism_for_all_n() {
    let before = snapshot_matrix();
    for n in [1usize, 2, 3, 4, 5, 8] {
        let ns = n.to_string();
        let out1 = run_script(&["--shards", &ns, "--dry-run-plan"]);
        let out2 = run_script(&["--shards", &ns, "--dry-run-plan"]);
        assert_eq!(
            out1.stdout, out2.stdout,
            "two consecutive --dry-run-plan runs for n={n} must be byte-identical"
        );
        let plan = parse_stdout_json(&out1);
        assert_eq!(
            plan.get("num_shards").and_then(JsonValue::as_u64),
            Some(n as u64)
        );
        assert_eq!(plan.get("total").and_then(JsonValue::as_u64), Some(98));
        let shards = plan
            .get("shards")
            .and_then(JsonValue::as_array)
            .expect("shards array");
        assert_eq!(shards.len(), n);

        let base = 98 / n;
        let rem = 98 % n;
        let mut seen = [false; 98];
        let mut sorted_union = Vec::new();
        for (k, shard) in shards.iter().enumerate() {
            let expected_count = base + usize::from(k < rem);
            let count = shard.get("count").and_then(JsonValue::as_u64).unwrap() as usize;
            assert_eq!(count, expected_count, "n={n} shard={k} exact quota");
            let indices: Vec<usize> = shard
                .get("indices")
                .and_then(JsonValue::as_array)
                .expect("indices array")
                .iter()
                .map(|v| v.as_u64().expect("index u64") as usize)
                .collect();
            assert_eq!(indices.len(), expected_count);
            for pair in indices.windows(2) {
                assert!(pair[0] < pair[1], "indices within shard must be ascending");
            }
            for &idx in &indices {
                assert!(idx < 98);
                assert!(!seen[idx], "duplicate index {idx}");
                seen[idx] = true;
                sorted_union.push(idx);
            }
        }
        assert!(seen.iter().all(|x| *x), "n={n} union covers 0..97");
        sorted_union.sort_unstable();
        assert_eq!(sorted_union, (0..98).collect::<Vec<usize>>());
    }
    before.assert_unchanged();
}

#[test]
fn shards4_balance_and_compile_unit_grouping_bounds() {
    let before = snapshot_matrix();
    let out = run_script(&["--shards", "4", "--dry-run-plan"]);
    let plan = parse_stdout_json(&out);
    let shards = plan.get("shards").and_then(JsonValue::as_array).unwrap();
    let mut weights = Vec::new();
    for s in shards {
        let c = s.get("count").and_then(JsonValue::as_u64).unwrap();
        assert!((24..=25).contains(&c), "n=4 count must be 24..=25, got {c}");
        weights.push(s.get("weight").and_then(JsonValue::as_u64).unwrap());
    }
    let max_w = *weights.iter().max().unwrap();
    let min_w = *weights.iter().min().unwrap();
    assert!(min_w > 0);
    assert!(
        (max_w as f64) <= 1.25 * (min_w as f64),
        "n=4 weight max/min must be <= 1.25, got {weights:?}"
    );

    // Distinct compile-unit group instances summed over the 4 shards.
    // Measured: 36 groups total -> new packing yields 36 (zero split groups),
    // whereas the legacy LPT packing yielded 82 instances. Assert a robust bound
    // well below old LPT and well below 1.45 * 36 (~52).
    let code = r#"
import importlib.util, json, pathlib, sys
root = pathlib.Path(sys.argv[1])
p = root / "tests/scripts/run_red_green_gate.py"
spec = importlib.util.spec_from_file_location("rg_pack_check", p)
m = importlib.util.module_from_spec(spec)
sys.modules["rg_pack_check"] = m
spec.loader.exec_module(m)
buckets = m.assign_shards(m.MUTATIONS, 4)
inst = sum(len({m._unit_group_key(m.MUTATIONS[i]) for i in b}) for b in buckets)
groups = {m._unit_group_key(x) for x in m.MUTATIONS}
print(json.dumps({"instances": inst, "groups": len(groups)}))
"#;
    let py_out = run_python(code, &[]);
    let summary = parse_stdout_json(&py_out);
    let inst = summary
        .get("instances")
        .and_then(JsonValue::as_u64)
        .unwrap();
    let groups = summary.get("groups").and_then(JsonValue::as_u64).unwrap();
    assert_eq!(groups, 36);
    assert!(
        inst <= groups * 145 / 100 && inst < 82,
        "compile-unit group instances {inst} should be well below legacy LPT (82)"
    );
    before.assert_unchanged();
}

#[test]
fn python_linker_env_mutations_and_preflight_contracts() {
    let before = snapshot_matrix();
    let code = r#"
import importlib.util, json, os, pathlib, subprocess, sys
root = pathlib.Path(sys.argv[1])
p = root / "tests/scripts/run_red_green_gate.py"
spec = importlib.util.spec_from_file_location("rg_env_check", p)
m = importlib.util.module_from_spec(spec)
sys.modules["rg_env_check"] = m
spec.loader.exec_module(m)

assert len(m.MUTATIONS) == 98
assert m.preflight_mutations(root, m.MUTATIONS) == []

# Opt-out works in a fresh subprocess and returns {}.
opt_out = subprocess.run(
    [sys.executable, "-c",
     "import importlib.util,sys; s=importlib.util.spec_from_file_location('rg_o', sys.argv[1]); "
     "m=importlib.util.module_from_spec(s); sys.modules['rg_o']=m; s.loader.exec_module(m); "
     "assert m._fast_linker_env() == {}, m._fast_linker_env()", str(p)],
    cwd=str(root), env=dict(os.environ, AIWEB_GATE_NO_FAST_LINKER="1"),
    capture_output=True, text=True)
assert opt_out.returncode == 0, opt_out.stderr

# Opt-out is honored even after the cache was populated.
m._fast_linker_env()
old_flag = os.environ.get("AIWEB_GATE_NO_FAST_LINKER")
os.environ["AIWEB_GATE_NO_FAST_LINKER"] = "1"
try:
    assert m._fast_linker_env() == {}
finally:
    if old_flag is None:
        os.environ.pop("AIWEB_GATE_NO_FAST_LINKER", None)
    else:
        os.environ["AIWEB_GATE_NO_FAST_LINKER"] = old_flag

# Default result: all values are str and repeated calls are identical.
d1 = m._fast_linker_env()
d2 = m._fast_linker_env()
assert isinstance(d1, dict)
assert d1 == d2
assert all(isinstance(k, str) and isinstance(v, str) for k, v in d1.items())

# Without explicit caller linker override, Windows auto-selects rust-lld.exe.
clean_env = dict(os.environ)
clean_env.pop("AIWEB_GATE_NO_FAST_LINKER", None)
for k in list(clean_env):
    if k.startswith("CARGO_TARGET_") and k.endswith("_LINKER"):
        clean_env.pop(k)
auto_p = subprocess.run(
    [sys.executable, "-c",
     "import importlib.util,json,sys; s=importlib.util.spec_from_file_location('rg_a', sys.argv[1]); "
     "m=importlib.util.module_from_spec(s); sys.modules['rg_a']=m; s.loader.exec_module(m); "
     "print(json.dumps(m._fast_linker_env()))", str(p)],
    cwd=str(root), env=clean_env, capture_output=True, text=True)
assert auto_p.returncode == 0, auto_p.stderr
auto_d = json.loads(auto_p.stdout)
assert isinstance(auto_d, dict) and all(isinstance(v, str) for v in auto_d.values())
if sys.platform == "win32":
    assert "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER" in auto_d, auto_d
    assert auto_d["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"].endswith("rust-lld.exe")
    assert pathlib.Path(auto_d["CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER"]).is_file()

# assign_shards contract checks including ValueError and exact quotas.
for bad in (0, -1, -4):
    try:
        m.assign_shards(m.MUTATIONS, bad)
    except ValueError:
        pass
    else:
        raise AssertionError(f"expected ValueError for n={bad}")
assert m.assign_shards(m.MUTATIONS, 1) == [list(range(98))]
for n in (2, 3, 4, 5, 8, 16):
    b1 = m.assign_shards(m.MUTATIONS, n)
    b2 = m.assign_shards(m.MUTATIONS, n)
    assert b1 == b2 and len(b1) == n
    base, rem = divmod(98, n)
    expected = [base + 1 if k < rem else base for k in range(n)]
    assert [len(b) for b in b1] == expected
    assert all(b == sorted(b) for b in b1)
    assert sorted(i for b in b1 for i in b) == list(range(98))

print(json.dumps({"auto_fast_linker": auto_d, "len_mutations": len(m.MUTATIONS)}))
"#;
    let out = run_python(code, &[]);
    let summary = parse_stdout_json(&out);
    assert_eq!(
        summary.get("len_mutations").and_then(JsonValue::as_u64),
        Some(98)
    );
    before.assert_unchanged();
}
