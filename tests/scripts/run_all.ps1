$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
New-Item -ItemType Directory -Force 'tests/results' | Out-Null
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Rust cargo not installed: Rust tests NOT EXECUTED' }
cargo fmt --all; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo test --workspace --all-targets -- --nocapture; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
cargo clippy --workspace --all-targets -- -D warnings; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_traceability.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase1.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase2.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase3.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase4.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase5.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase6.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase7.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase8.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase9.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_supply_chain.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v12.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v13.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v14.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v15.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v16.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v17.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase10.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v18.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase11.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v19.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase13.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v110.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_wbs_phase14.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
python tests/scripts/validate_sec_catalog_v111.py; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host 'Chromium oracle is a separate test; run in tests/playwright after npm install + npx playwright install chromium.'
