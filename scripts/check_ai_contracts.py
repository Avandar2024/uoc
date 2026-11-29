#!/usr/bin/env python3
"""Static sanity checks; does NOT replace rustc or gameplay differential tests."""
from pathlib import Path
import ast,tomllib,re,sys
p=Path(__file__).resolve().parents[1];src=p/'crates/planning/src'
errors=[]
with (p/'crates/planning/Cargo.toml').open('rb') as f:deps=tomllib.load(f).get('dependencies',{})
if 'uoc-simulation' in deps or 'bevy' in deps:errors.append('planning may not depend on simulation or Bevy')
with (p/'crates/runtime/Cargo.toml').open('rb') as f:rt=tomllib.load(f)
if 'ai-support' not in rt.get('features',{}):errors.append('runtime ai-support feature missing')
s=(src/'catalog.rs').read_text()
expected=[m.group(1) for m in re.finditer(r'key:\s*"([^"]+)"',s)]
if len(expected)!=23 or len(set(expected))!=23:errors.append('catalog must cover 23 unique registered missions')
for file in (src/'missions').glob('*.rs'):
 text=file.read_text()
 if re.search(r'fn find_future_state\([^}]+Ok\(MissionSearchOutcome::NoCandidate\)',text,re.S):
  errors.append(f'{file.name} falsely treats missing implementation as no candidate')
 if 'uoc_simulation' in text:errors.append(f'{file} contains forbidden authority reference')
for name in ('coordinator.rs','actions.rs','future.rs','board.rs','routers/mod.rs','evaluation/mod.rs'):
 if not (src/name).is_file():errors.append(f'missing {name}')
for name in ('attack','clear_route','positioning','matching'):
 if not (src/f'playbook/{name}.rs').exists():errors.append(f'missing playbook {name}')
if (src/'evaluation.rs').exists():errors.append('evaluation.rs conflicts with evaluation/mod.rs')
# Root task file may not currently match introduced behavior; check only structural presence.
if 'PlanningError::NotImplemented' not in (src/'missions/logistics.rs').read_text(): errors.append('mission stubs must remain explicit failures')
if errors:
 print('AI CONTRACT FAIL:\n'+'\n'.join(errors));sys.exit(1)
print('AI source catalog, explicit stubs, and dependency boundaries passed')
