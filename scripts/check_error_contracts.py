#!/usr/bin/env python3
"""Static API checks, not a Rust type checker. cargo check remains mandatory."""
from pathlib import Path
import re, sys, tomllib
root = Path(__file__).resolve().parents[1]
errors=[]
with (root/'Cargo.toml').open('rb') as f: w=tomllib.load(f)
if w['workspace']['dependencies'].get('thiserror') != '2':
    errors.append('Workspace must use thiserror 2')
for p in root.glob('crates/*'):
    # The verified numerical kernel returns value outcomes. Its callers
    # translate them to crate-specific errors at their existing boundaries.
    if p.name == 'kernel':
        continue
    if not (p/'src/error.rs').is_file():
        errors.append(f'{p.name} missing error.rs')
        continue
    body=(p/'src/error.rs').read_text()
    if 'thiserror::Error' not in body or 'pub enum ' not in body:
        errors.append(f'{p.name} missing typed error derivation')
    with (p/'Cargo.toml').open('rb') as f: manifest=tomllib.load(f)
    if 'thiserror' not in manifest.get('dependencies', {}):
        errors.append(f'{p.name} missing thiserror dependency')
runtime=(root/'crates/runtime/src/lib.rs').read_text()
# rustfmt may split the match alternatives across lines; compare collapsed text.
runtime_c=re.sub(r'\s+',' ',runtime)
if 'fn public_error_code(' not in runtime:
    errors.append('missing sanitized error classifier')
if 'SimulationError::InvalidPatch(_) | SimulationError::InvariantViolation' not in runtime_c:
    errors.append('internal state errors not classified as internal')
if 'UiRejectCode::InternalFailure' not in runtime:
    errors.append('missing internal failure UI code')
if 'pub enum StatePatch' in (root/'crates/simulation/src/transition.rs').read_text():
    errors.append('StatePatch capability leaked')
if errors:
    print('FAIL\n'+'\n'.join(errors));sys.exit(1)
print('Static error contracts passed (Rust compilation still required)')
