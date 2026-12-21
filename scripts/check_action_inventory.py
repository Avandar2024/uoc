#!/usr/bin/env python3
"""Check action_inventory.csv against explicit Rust action catalog + handler scaffolds."""
import argparse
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
errors=[]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--source', type=Path, help='also verify inventory definitions against decompiled_game.py (read as text only)')
source = parser.parse_args().source
# Explicit project policy for the two undecorated entry points.
special_phases = {'action_start_turn': 'StartTurnOnly', 'action_debug_end_game': 'PlayingOnly'}
source_phases = {}
phase_decorators = {'@action': 'PlayingOnly', '@deployment_phase': 'DeploymentOnly',
                    '@action_and_deployment': 'DeploymentOrPlaying'}
undecorated = set(special_phases)
if source is not None:
    try:
        lines = source.read_text(encoding='utf-8').splitlines()
    except (OSError, UnicodeError) as exc:
        parser.error(f'cannot read source: {exc}')
    # Inspect Game's direct methods, not helpers or similarly named methods in
    # another class. A later redefinition would shadow a listed signature.
    in_game = False
    source_sites = {}
    for lineno, line in enumerate(lines, 1):
        if line and not line[0].isspace() and not line.startswith('#'):
            in_game = bool(re.match(r'class Game\s*[( :]', line))
        method = re.match(r'^    def ((?:action_|deployment_)\w+)\s*\(', line) if in_game else None
        if method:
            source_sites.setdefault(method[1], []).append(lineno)
    listed = {row['method'] for row in rows}
    for name, sites in source_sites.items():
        if name not in listed:
            errors.append(f'{name}: unlisted source action at line {sites[0]}')
        if len(sites) > 1:
            errors.append(f'{name}: duplicate source definitions at {sites}')
    for row in rows:
        number = int(row['legacy_source_line'])
        definition = f"    def {row['method']}({row['parameters']}):"
        if number not in source_sites.get(row['method'], ()) or lines[number - 1].rstrip() != definition:
            errors.append(f"{row['method']}: source definition mismatch at line {number}")
            continue
        name = row['method']
        decorators = []
        i = number - 2
        while i >= 0 and lines[i].lstrip().startswith('@'):
            decorators.append(lines[i].strip())
            i -= 1
        if not decorators and name in undecorated:
            continue  # special entry points: no phase family inferred from a decorator
        if name in undecorated or len(decorators) != 1 or decorators[0] not in phase_decorators:
            errors.append(f'{name}: unexpected source decorators {decorators!r}')
        else:
            source_phases[name] = phase_decorators[decorators[0]]

def identifiers(raw):
    return [part.strip() for part in raw.strip().removesuffix(',').split(',')] if raw.strip() else []

parameters = {
    row['method']: [p.partition('=')[0].strip() for p in identifiers(row['parameters'])[1:]]
    for row in rows
}
# The rustfmt-formatted top-level handlers end at an unindented closing brace.
# Keep labels local: a matching error in a different function is not evidence.
handler_labels = {}
strict_stubs = set()
for path in handlers:
    for name, body in re.findall(r'^pub\(crate\) fn (\w+)\s*\((.*?)^\}', path.read_text(), re.M | re.S):
        if name in handler_labels:
            errors.append('duplicate typed handler ' + name)
        # An unported handler must *only* return its named error. A fallback
        # below a successful branch is not an unconditional stub.
        signature, _, implementation = body.partition('{')
        # Ignore the unused-parameter prefix in fail-closed handlers.
        bindings = re.findall(r'(?:^|,)\s*_?(\w+)\s*:', signature.partition(')')[0])
        if name in parameters and bindings[2:] != parameters[name]:
            errors.append(f'{name}: handler parameters {bindings[2:]}, expected {parameters[name]}')
        if re.fullmatch(r'\s*Err\(SimulationError::NotImplemented\(\s*"' + re.escape(name)
                        + r'"\s*,?\s*\)\)\s*', implementation):
            strict_stubs.add(name)
        handler_labels[name] = set(re.findall(r'SimulationError::NotImplemented\(\s*"([^"]+)"', body))
# Cargo fmt may reflow long signatures/literals; compare token streams with
# whitespace removed so these checks stay formatting-independent.
# Bind each direct handler call to its match arm rather than checking that
# a call exists somewhere in rules.rs (two same-typed handlers can swap).
dispatch = re.findall(
    r'GameAction::(\w+)\s*(?:\{([^{}]*)\})?\s*=>\s*\{?\s*'
    r'action_rules::\w+::(\w+)\s*\(([^)]*)\)',
    rules.split('#[cfg(test)]\nmod tests', 1)[0],
)
routes = {variant: method for variant, _, method, _ in dispatch}
# Same-typed arguments can be swapped without any compiler diagnostic.
for variant, fields, name, args in dispatch:
    if name not in parameters:
        continue  # Catalog comparison below reports unknown targets.
    params = parameters[name]
    if sorted(identifiers(fields)) != sorted(params):
        errors.append(f'{name}: {variant} must bind fields directly by name: {params}')
    if identifiers(args) != ['state', 'command', *params]:
        errors.append(f'{name}: expected dispatcher arguments state, command followed by {params}')

variants = re.findall(r'^\s+([A-Z][A-Za-z0-9]+)(?:\s*\{|,)',
                      actions.split('pub enum GameAction {', 1)[1].split('\n}', 1)[0], re.M)
# GameAction::spec() looks up metadata through kind(), independently of the
# simulation dispatcher. Both paths must identify the same action.
kind_pairs = re.findall(r'Self::(\w+)\s*(?:\{\s*\.\.\s*\})?\s*=>\s*ActionKind::(\w+)', actions)
if sorted(name for name, _ in kind_pairs) != sorted(variants):
    errors.append('GameAction kind mappings missing, duplicated or unexpected')
for name, kind in kind_pairs:
    if name != kind:
        errors.append(f'GameAction::{name} maps to ActionKind::{kind}')
if len(routes) != len(dispatch) or set(routes) != set(variants):
    errors.append('dispatcher variants missing, duplicated or unexpected')
if len(rows)!=63:errors.append(f'expected 63 inventory rows, got {len(rows)}')
if len({r['method'] for r in rows})!=len(rows):errors.append('duplicate source method')
if len(variants)!=len(rows):errors.append(f'GameAction has {len(variants)} variants, inventory has {len(rows)}')
if len(set(variants))!=len(rows):errors.append('GameAction variants not unique')
# Compare each catalog entry as a unit: independent membership tests miss
# swapped line numbers and cannot detect reordered or changed parameters.
expected = {
    r['method']: (int(r['legacy_source_line']), r['parameters'].split(', ')[1:])
    for r in rows
}
seen = set()
catalog_kinds = set()
for block in re.findall(r'\bActionSpec\s*\{([^{}]*)\}', cat):
    method = re.search(r'\bsource_method\s*:\s*"(\w+)"', block)
    if method is None:  # e.g. the ActionSpec struct definition
        continue
    name = method[1]
    phases = re.findall(r'\bphase\s*:\s*ActionPhaseFamily::(\w+)\s*,', block)
    if name in special_phases and phases != [special_phases[name]]:
        errors.append(f'{name}: project policy requires {special_phases[name]}')
    if name in source_phases and phases != [source_phases[name]]:
        errors.append(f'{name}: source decorator requires {source_phases[name]}')
    expected_access = 'TrustedDebug' if name == 'action_debug_end_game' else 'PlayerOrAi'
    if re.findall(r'\baccess\s*:\s*ActionAccess::(\w+)\s*,', block) != [expected_access]:
        errors.append(f'{name}: expected ActionAccess::{expected_access}')
    kind = re.search(r'\bkind\s*:\s*ActionKind::(\w+)', block)
    if kind is None or kind[1] in catalog_kinds:
        errors.append('missing or duplicate ActionKind for ' + name)
    else:
        catalog_kinds.add(kind[1])
        target = routes.get(kind[1])
        if target != name:
            errors.append(f'{kind[1]}: dispatcher calls {target!r}, catalog expects {name!r}')
    if name in seen:
        errors.append('duplicate ActionSpec method ' + name)
    seen.add(name)
    line = re.search(r'\bsource_line\s*:\s*(\d+)\s*,', block)
    params = re.search(r'\bsource_parameters\s*:\s*&\s*\[([^\]]*)\]', block)
    if not line or not params:
        errors.append('missing ActionSpec signature fields for ' + name)
        continue
    signature = (int(line[1]), re.findall(r'"([^"]*)"', params[1]))
    if name in expected and signature != expected[name]:
        errors.append(f'{name}: catalog {signature!r}, inventory {expected[name]!r}')
# Check the actual slot selected by spec(), not just the metadata in each row.
table = re.search(r'pub static ACTION_SPECS\s*:[^=]+=\s*\[(.*?)^\];', cat, re.M | re.S)
slots = re.findall(r'\bkind\s*:\s*ActionKind::(\w+)', table[1]) if table else []
lookups = re.findall(r'Self::(\w+)\s*=>\s*&ACTION_SPECS\s*\[\s*(\d+)\s*\]', cat)
if len(slots) != len(rows) or sorted(kind for kind, _ in lookups) != sorted(variants):
    errors.append('ActionKind spec lookup table missing, duplicated or unexpected')
for kind, index in lookups:
    slot = int(index)
    actual = slots[slot] if slot < len(slots) else None
    if actual != kind:
        errors.append(f'ActionKind::{kind}: slot {slot} contains {actual!r}')
if seen != expected.keys():
    errors.append(f'ActionSpec source methods differ: {sorted(seen ^ expected.keys())}')
# Ported actions must have fixtures in uoc-simulation; every other action must fail closed.
# Keep this list in sync with docs/ACTION_CONTRACTS.md and the changelog.
implemented = {
    # Opt-in original rules, not claims of legacy equivalence.
    "action_combat", "action_assault_crossing", "action_pindown", "action_set_piece_attack",
    "action_suppressive_fire", "action_naval_assault", "action_air_attack",
    "action_saturation_strike", "action_flying_artillery", "action_naval_bombardment",
    'action_motor_pool',
    'action_supply_dump',
    'action_entrenchment',
    'action_no_retreat',
    'action_rearguard',
    'action_elastic_defense',
    'action_bridge_repair',
    'action_bridge_create',
    'action_hq_upgrade',
    'action_enroute_unit',

    'action_add_pending_card', 'action_air_supply', 'action_card_arty_prep',
    'action_card_elite_store', 'action_card_espionage', 'action_card_truck',
    'action_change_card_position', 'action_deploy_truck', 'action_elite_store_deploy_to_unit',
    'action_end_turn', 'action_long_range_recon', 'action_play_card', 'action_power_hq',
    'action_recoup_card', 'action_reorg_truck', 'action_set_trucks', 'action_supply_emergency',
    'deployment_end', 'deployment_store_deploy_to_unit',
}
# Battle-local implementations awaiting accepted/rejected and rollback fixtures.
partial = {
    # Opt-in original implementation awaiting the headless fixture gate.
    "action_move", "action_start_turn",
    'action_end_game', 'action_surrender_game', 'action_hq_move', 'action_hq_reorg',
    'action_enroute_hq', 'action_bridge_destroy', 'action_card_sabotage',
    'action_precision_bombing', 'action_deploy', 'action_reorg',
}
if implemented & partial or (implemented | partial) - expected.keys():
    errors.append('invalid or overlapping action implementation status')
for row in rows:
    name = row['method']
    if name not in handler_labels:
        errors.append('missing typed handler ' + name)
        continue
    # Emergency HQ still uses its named error for absent lightweight inputs.
    labels = set() if name in implemented | partial and name != 'action_supply_emergency' else {name}
    if handler_labels[name] != labels:
        errors.append(f'{name}: unexpected NotImplemented labels {sorted(handler_labels[name])}')
    if name in implemented | partial:
        if name in strict_stubs:
            errors.append(f'{name}: port reverted to an unconditional stub')
    elif name not in strict_stubs:
        errors.append(f'{name}: unported handler is not an unconditional stub')
if 'LegacyUnmapped' in actions or 'LegacyUnmapped' in rules:errors.append('legacy escape hatch still present')
if errors:
 print('FAIL action inventory:')
 print('\n'.join(errors))
 sys.exit(1)
print(f'PASS: {len(rows)} action methods => variants + specs + typed handlers ({len(implemented)} ported, {len(partial)} partial, {len(strict_stubs)} unconditional stubs)')
