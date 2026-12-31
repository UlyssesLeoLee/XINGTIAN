import json, hashlib, os, re, collections

ALLOW_TOKENS = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unicode-3.0"}
KNOWN_PERMISSIVE_EXTRA = {"Unlicense", "Zlib", "CC0-1.0"}

def sha256_file(p):
    h = hashlib.sha256()
    with open(p, 'rb') as f:
        for chunk in iter(lambda: f.read(65536), b''):
            h.update(chunk)
    return h.hexdigest()

def tokens_of(lic):
    return set(t for t in re.split(r'[\s\(\)/]+', lic or '') if t and t not in ('OR', 'AND', 'WITH') and not t.startswith('LLVM-exception') and t != 'GCC-exception-2.0' and t != 'GPL-3.0-with-autoconf-exception' and t != 'autoconf-exception-2.0')

def classify(lic):
    if not lic:
        return 'MISSING_LICENSE_METADATA'
    toks = tokens_of(lic)
    unknown = toks - ALLOW_TOKENS
    if not unknown:
        return 'allowlist_clean'
    # classify notable categories
    if any(k in lic for k in ('MPL', 'GPL', 'LGPL', 'AGPL', 'SSPL')):
        return 'copyleft_or_weak_copyleft_attention'
    if 'Unicode-DFS' in lic:
        return 'non_allowlisted_license_review'
    return 'other_non_allowlisted_review'

def audit(meta_path, root_name, tree_path, lock_path, out_path):
    d = json.load(open(meta_path, encoding='utf-8'))
    pkgs_all = d['packages']
    pkgs = [p for p in pkgs_all if p['name'] != root_name]
    # unique by name@version
    uniq = {}
    for p in pkgs:
        uniq[f"{p['name']}@{p['version']}"] = p
    groups = collections.defaultdict(list)
    flagged = []
    for key in sorted(uniq):
        p = uniq[key]
        lic = p.get('license')
        lic_file = p.get('license_file')
        lic_file_text = None
        if not lic and lic_file:
            lp = os.path.join(os.path.dirname(p['manifest_path']), lic_file)
            if os.path.exists(lp):
                lic_file_text = open(lp, encoding='utf-8', errors='replace').read()[:2000]
        label = lic or (f'FILE:{lic_file}' if lic_file else 'NONE')
        cat = classify(lic)
        groups[label].append(key)
        if cat != 'allowlist_clean':
            flagged.append({'package': key, 'license': label, 'category': cat})
    tree_hash = sha256_file(tree_path) if os.path.exists(tree_path) else None
    lock_hash = sha256_file(lock_path)
    result = {
        'status': 'DRAFT_PENDING_SIGNATURE',
        'root_package_excluded': root_name,
        'packages_in_metadata_including_root': len(pkgs_all),
        'unique_third_party_name_version_count': len(uniq),
        'unique_third_party_crate_name_count': len(set(p['name'] for p in pkgs)),
        'cargo_tree_sha256': tree_hash,
        'cargo_lock_sha256': lock_hash,
        'license_groups': {k: {'count': len(v), 'packages': v} for k, v in sorted(groups.items(), key=lambda kv: (-len(kv[1]), kv[0]))},
        'non_allowlisted_flagged_count': len(flagged),
        'non_allowlisted_flagged': flagged,
        'allowlist_definition': sorted(ALLOW_TOKENS),
        'packages_detail': {k: {'license': uniq[k].get('license'), 'license_file': uniq[k].get('license_file')} for k in sorted(uniq)},
    }
    json.dump(result, open(out_path, 'w', encoding='utf-8'), indent=2, ensure_ascii=False)
    return result

boa = audit('F:/XINGTIAN_poc/boa_metadata.json', 'dec02-boa-poc', 'F:/XINGTIAN_poc/logs/boa_tree.txt', 'F:/XINGTIAN_poc/dec02-boa/Cargo.lock', 'F:/XINGTIAN_poc/boa_license_closure.json')
html = audit('F:/XINGTIAN_poc/html_metadata.json', 'dec03-html-poc', 'F:/XINGTIAN_poc/logs/html_tree.txt', 'F:/XINGTIAN_poc/dec03-html/Cargo.lock', 'F:/XINGTIAN_poc/html_license_closure.json')
stylo = audit('F:/XINGTIAN_poc/logs/stylo_metadata.json', 'stylo-probe', 'F:/XINGTIAN_poc/logs/stylo_tree.txt', 'F:/XINGTIAN_poc/stylo-probe/Cargo.lock', 'F:/XINGTIAN_poc/stylo_license_closure.json')

lines = []
for name, r in [('BOA', boa), ('HTML', html), ('STYLO(metadata-only)', stylo)]:
    lines.append(f"=== {name} unique_third_party={r['unique_third_party_name_version_count']} unique_names={r['unique_third_party_crate_name_count']} tree_sha256={r['cargo_tree_sha256']} lock_sha256={r['cargo_lock_sha256']}")
    for lic, g in r['license_groups'].items():
        lines.append(f"  {lic}: {g['count']}")
    lines.append(f"  FLAGGED ({r['non_allowlisted_flagged_count']}): " + '; '.join(f"{x['package']}[{x['license']}|{x['category']}]" for x in r['non_allowlisted_flagged']))
open('F:/XINGTIAN_poc/logs/license_summary.txt', 'w', encoding='utf-8').write('\n'.join(lines) + '\n')
print('\n'.join(lines))
