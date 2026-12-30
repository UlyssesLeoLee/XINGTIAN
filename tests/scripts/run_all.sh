#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p tests/results
if ! command -v cargo >/dev/null 2>&1; then echo 'ERROR: Rust cargo not installed; Rust tests NOT EXECUTED'; exit 3; fi
cargo fmt --all
cargo test --workspace --all-targets -- --nocapture
cargo clippy --workspace --all-targets -- -D warnings
python3 tests/scripts/validate_traceability.py
python3 tests/scripts/validate_wbs.py
python3 tests/scripts/validate_wbs_phase1.py
python3 tests/scripts/validate_wbs_phase2.py
python3 tests/scripts/validate_wbs_phase3.py
python3 tests/scripts/validate_wbs_phase4.py
python3 tests/scripts/validate_wbs_phase5.py
python3 tests/scripts/validate_wbs_phase6.py
python3 tests/scripts/validate_wbs_phase7.py
python3 tests/scripts/validate_wbs_phase8.py
python3 tests/scripts/validate_wbs_phase9.py
python3 tests/scripts/validate_supply_chain.py
python3 tests/scripts/validate_sec_catalog.py
python3 tests/scripts/validate_sec_catalog_v12.py
python3 tests/scripts/validate_sec_catalog_v13.py
python3 tests/scripts/validate_sec_catalog_v14.py
python3 tests/scripts/validate_sec_catalog_v15.py
python3 tests/scripts/validate_sec_catalog_v16.py
python3 tests/scripts/validate_sec_catalog_v17.py
python3 tests/scripts/validate_wbs_phase10.py
python3 tests/scripts/validate_sec_catalog_v18.py
python3 tests/scripts/validate_wbs_phase11.py
python3 tests/scripts/validate_sec_catalog_v19.py
python3 tests/scripts/validate_wbs_phase13.py
python3 tests/scripts/validate_sec_catalog_v110.py
python3 tests/scripts/validate_wbs_phase14.py
python3 tests/scripts/validate_sec_catalog_v111.py
if [[ "${RUN_BROWSER_ORACLE:-0}" == "1" ]]; then
  (cd tests/playwright && npm install && npx playwright install chromium && npm test)
else
  echo 'Chromium oracle skipped. Set RUN_BROWSER_ORACLE=1 to run separately (NOT native compatibility).'
fi
