#!/usr/bin/env python3
"""Check action_inventory.csv against explicit Rust action catalog + handler scaffolds."""
import csv
import re
import sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
rows=list(csv.DictReader((ROOT/'docs/action_inventory.csv').open()))
actions=(ROOT/'crates/domain/src/actions.rs').read_text()
cat=(ROOT/'crates/domain/src/action_catalog.rs').read_text()
rules=(ROOT/'crates/simulation/src/rules.rs').read_text()
handlers=list((ROOT/'crates/simulation/src/action_rules').glob('*.rs'))
all_handlers='\n'.join(x.read_text() for x in handlers)
errors=[]
# Cargo fmt may reflow long signatures/literals; compare token streams with
# whitespace removed so these checks stay formatting-independent.
rules_c=re.sub(r'\s+','',rules)
handlers_c=re.sub(r'\s+','',all_handlers)
if len(rows)!=63:errors.append(f'expected 63 inventory rows, got {len(rows)}')
if len({r['method'] for r in rows})!=len(rows):errors.append('duplicate source method')
variants=re.findall(r'^\s+([A-Z][A-Za-z0-9]+)(?:\s*\{|,)',actions.split('pub enum GameAction {',1)[1].split('\n}',1)[0],re.M)
if len(variants)!=len(rows):errors.append(f'GameAction has {len(variants)} variants, inventory has {len(rows)}')
if len(set(variants))!=len(rows):errors.append('GameAction variants not unique')
metadata=re.findall(r'source_method: "([^"]+)"',cat)
if sorted(metadata)!=sorted(r['method'] for r in rows):errors.append('ActionSpec source method list mismatch')
# Ported actions must have fixtures in uoc-simulation; every other action must fail closed.
# Keep this list in sync with docs/ACTION_CONTRACTS.md and the changelog.
implemented={'action_end_turn','deployment_end'}
for r in rows:
 m=r['method']
 if not re.search(r'pub\(crate\) fn '+re.escape(m)+r'\s*\(',all_handlers):errors.append('missing typed handler '+m)
 if f'::{m}(state,command' not in rules_c:errors.append('missing exhaustive dispatcher '+m)
 if m in implemented:
  if f'NotImplemented("{m}"' in handlers_c:errors.append('ported handler is still a stub '+m)
 else:
  if f'NotImplemented("{m}"' not in handlers_c:errors.append('handler does not explicitly fail '+m)
 if f'source_line: {r["legacy_source_line"]}' not in cat:errors.append('missing source line '+str(r['legacy_source_line']))
if 'LegacyUnmapped' in actions or 'LegacyUnmapped' in rules:errors.append('legacy escape hatch still present')
if errors:
 print('FAIL action inventory:')
 print('\n'.join(errors))
 sys.exit(1)
print(f'PASS: {len(rows)} action methods => variants + specs + typed handlers ({len(implemented)} ported) + fail-closed stubs')
