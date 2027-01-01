use boa_engine::ast::scope::Scope;
use boa_engine::interner::Interner;
use boa_engine::Source;
use boa_parser::Parser;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::panic::catch_unwind;

use crate::json::{quote, truncate_chars};

fn walk_js(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            walk_js(&p, out);
        } else if p.extension().and_then(|s| s.to_str()).map(|e| e.eq_ignore_ascii_case("js")).unwrap_or(false) {
            out.push(p);
        }
    }
}

fn do_script(bytes: &[u8]) -> Result<(), String> {
    let mut parser = Parser::new(Source::from_bytes(bytes));
    parser
        .parse_script(&Scope::new_global(), &mut Interner::new())
        .map(|_| ())
        .map_err(|e| format!("{}", e))
}

fn do_module(bytes: &[u8]) -> Result<(), String> {
    let mut parser = Parser::new(Source::from_bytes(bytes));
    parser
        .parse_module(&Scope::new_global(), &mut Interner::new())
        .map(|_| ())
        .map_err(|e| format!("{}", e))
}

fn cluster_key(err: &str) -> String {
    let first = err.lines().next().unwrap_or("").trim();
    let c: String = first.chars().take(90).collect();
    c
}

pub fn run_parse_scan(dir_str: &str, out_json: &str) -> i32 {
    let root = PathBuf::from(dir_str);
    let mut files = Vec::new();
    walk_js(&root, &mut files);
    files.sort();
    let abs_root = fs::canonicalize(&root).map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or_else(|_| dir_str.to_string());

    let mut file_count = 0u64;
    let mut total_bytes = 0u64;
    let mut script_ok_count = 0u64;
    let mut script_ok_bytes = 0u64;
    let mut module_ok_count = 0u64;
    let mut module_ok_bytes = 0u64;
    let mut both_ok_count = 0u64;
    let mut failures_json = Vec::new();
    let mut clusters: BTreeMap<String, u64> = BTreeMap::new();

    for f in &files {
        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        let bytes = match fs::read(f) {
            Ok(b) => b,
            Err(e) => {
                failures_json_err(&mut failures_json, &mut clusters, &rel, 0, false, false, &format!("io error: {}", e), "");
                continue;
            }
        };
        let len = bytes.len() as u64;
        file_count += 1; total_bytes += len;
        let sres = catch_unwind(|| do_script(&bytes[..])).unwrap_or(Err("PANIC in script parser".to_string()));
        let mres = catch_unwind(|| do_module(&bytes[..])).unwrap_or(Err("PANIC in module parser".to_string()));
        let s_ok = sres.is_ok();
        let m_ok = mres.is_ok();
        if s_ok { script_ok_count += 1; script_ok_bytes += len; }
        if m_ok { module_ok_count += 1; module_ok_bytes += len; }
        if s_ok && m_ok { both_ok_count += 1; }
        if !s_ok || !m_ok {
            let se = sres.err().unwrap_or_default();
            let me = mres.err().unwrap_or_default();
            let summary = if !se.is_empty() { format!("script: {}", se) } else { format!("module: {}", me) };
            *clusters.entry(cluster_key(&summary)).or_insert(0) += 1;
            failures_json.push(format!(
                "{{\"path\":{},\"bytes\":{},\"script_ok\":{},\"module_ok\":{},\"error\":{},\"script_error\":{},\"module_error\":{}}}",
                quote(&rel), len,
                s_ok, m_ok,
                quote(&truncate_chars(&summary, 240)),
                quote(&truncate_chars(&se, 240)),
                quote(&truncate_chars(&me, 240))
            ));
        }
    }

    let mut kv: Vec<(String, u64)> = clusters.into_iter().collect();
    kv.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let top: Vec<String> = kv.into_iter().take(15).map(|(k, c)| format!("{{\"count\":{},\"error_prefix\":{}}}", c, quote(&k))).collect();

    let rate = if total_bytes > 0 { script_ok_bytes as f64 / total_bytes as f64 } else { 0.0 };
    let final_json = format!(
        "{{\"command\":\"parse-scan\",\"scanned_dir\":{},\"exists\":{},\"file_count\":{},\"total_bytes\":{},\"script_ok_count\":{},\"script_ok_bytes\":{},\"module_ok_count\":{},\"module_ok_bytes\":{},\"both_ok_count\":{},\"script_byte_ok_ratio\":{:.6},\"top_error_prefixes\":[{}],\"failures\":[{}]}}\n",
        quote(&abs_root), root.exists(), file_count, total_bytes, script_ok_count, script_ok_bytes,
        module_ok_count, module_ok_bytes, both_ok_count, rate,
        top.join(","), failures_json.join(",")
    );
    write_out(out_json, &final_json)
}


fn failures_json_err(fj: &mut Vec<String>, clusters: &mut BTreeMap<String, u64>, rel: &str, len: u64, s: bool, m: bool, se: &str, _me: &str) {
    *clusters.entry(cluster_key(se)).or_insert(0) += 1;
    fj.push(format!("{{\"path\":{},\"bytes\":{},\"script_ok\":{},\"module_ok\":{},\"error\":{}}}", quote(rel), len, s, m, quote(&truncate_chars(se, 240))));
}

fn write_out(path: &str, content: &str) -> i32 {
    if let Some(parent) = Path::new(path).parent() { let _ = fs::create_dir_all(parent); }
    match fs::write(path, content) {
        Ok(_) => 0,
        Err(e) => { eprintln!("failed to write {}: {}", path, e); 2 }
    }
}
