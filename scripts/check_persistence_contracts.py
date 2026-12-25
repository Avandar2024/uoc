#!/usr/bin/env python3
"""Check that persistence cannot be used as a hidden authority shortcut."""
from pathlib import Path
import tomllib
root = Path(__file__).resolve().parents[1]
pkg = tomllib.loads((root/'crates/persistence/Cargo.toml').read_text())
deps = set(pkg['dependencies'])
assert {'rusqlite','ciborium','serde','zstd','blake3','uoc-simulation'} <= deps
assert 'bevy' not in deps and 'petgraph' not in deps
for name in ('rendering','interface','presentation','planning'):
    cfg=tomllib.loads((root/f'crates/{name}/Cargo.toml').read_text())
    assert 'uoc-persistence' not in cfg['dependencies'], name
sources = (root/'crates/persistence/src').glob('*.rs')
for path in sources:
    data=path.read_text()
    assert 'unsafe {' not in data, path
    assert 'unimplemented!()' not in data and 'todo!()' not in data, path
sql=(root/'crates/persistence/src/schema.sql').read_text()
assert all(x in sql for x in ['save_slots','action_journal','checkpoints','expected_revision'])
ck=(root/'crates/simulation/src/checkpoint.rs').read_text()
assert 'pub struct CommittedCheckpoint' in ck and 'revision: u64' in ck and 'pub revision:' not in ck
assert 'use uoc_simulation::GameState' not in (root/'crates/persistence/src/codec.rs').read_text()
print('persistence boundary, dependencies and fail-closed stubs: PASS')

rt=(root/'crates/runtime/src/save_bridge.rs').read_text()
assert 'TrustedSaveCoordinator' in rt and 'pub(crate) enum PublicSaveStatus' in rt
assert 'save-support' in (root/'crates/runtime/Cargo.toml').read_text()

# Check named journal tags and fields against the typed inventory.
import re
domain = root / 'crates/domain/src'
catalog = (domain / 'action_catalog.rs').read_text()
tags = dict(re.findall(r'kind: ActionKind::(\w+),\s+source_method: "([^"]+)"', catalog))
body = (domain / 'actions.rs').read_text().split('pub enum GameAction {')[1].split('\n}')[0]
fields = dict(re.findall(r'^    (\w+)(?: \{([^}]+)\})?,', body, re.M))
journal = (root / 'crates/persistence/src/codec/journal.rs').read_text()
rows = re.findall(r'^    "([^"]+)" => (\w+)(?: \{([^}]+)\})?,', journal, re.M)
assert len(tags) == len(fields) == 63
assert len(rows) == len({tag for tag, _, _ in rows}) == 62
assert {kind for _, kind, _ in rows} == set(fields) - {'DebugEndGame'}
assert 'GameAction::DebugEndGame' in journal and 'unresolved debug objectives' in journal
for tag, kind, raw in rows:
    assert tag == tags[kind], kind
    assert ''.join(raw.split()) == ''.join(fields[kind].split()).rstrip(','), kind
print('journal tags and fields: 62 mapped, unresolved debug action excluded')

# Use the repository's actual statements. This exercises SQLite independently
# of the Rust codecs and must never report a gameplay roundtrip.
import sqlite3
import tempfile
from contextlib import closing

queries = dict(re.findall(r'const (\w+): &str = "([^"]+)"', (root/'crates/persistence/src/store/sql.rs').read_text()))
with tempfile.TemporaryDirectory() as work:
    path = Path(work)/'journal.sqlite'
    zero, head = bytes(32), bytes([1])*32
    slot = ('local', 1, head, head, 1, 1, zero)
    with closing(sqlite3.connect(path)) as db:
        assert db.execute('PRAGMA journal_mode=WAL').fetchone() == ('wal',)
        db.execute('PRAGMA foreign_keys=ON')
        db.execute('PRAGMA synchronous=FULL')
        db.executescript(sql)
        with db:
            db.execute(queries['INSERT_SLOT'], slot)
            db.execute(queries['INSERT_CHECKPOINT'], ('local', 0, 1, 4, head, zero, b'init'))
        try:
            with db:
                db.execute(queries['INSERT_SLOT'], slot)
        except sqlite3.IntegrityError:
            pass
        else:
            raise AssertionError('duplicate slot')
        db.execute("CREATE TRIGGER fail BEFORE UPDATE ON save_slots BEGIN SELECT RAISE(ABORT,'fault'); END;")
        def append():
            with db:
                db.execute(queries['INSERT_ACTION'], ('local',1,0,1,b'action',zero,head))
                assert db.execute(queries['TAIL_BYTES'], ('local',0)).fetchone() == (134,)
                assert db.execute(queries['ADVANCE'], (1,head,None,'local',0)).rowcount == 1
        try:
            append()
        except sqlite3.IntegrityError as error:
            assert str(error) == 'fault'
        else:
            raise AssertionError('injected write failure ignored')
        assert not db.execute(queries['JOURNAL'], ('local',)).fetchall()
        db.execute('DROP TRIGGER fail')
        append()
        with db:
            assert db.execute(queries['ADVANCE'], (2,zero,None,'local',0)).rowcount == 0
    with closing(sqlite3.connect(path.as_uri()+'?mode=ro', uri=True)) as db:
        assert db.execute(queries['SLOTS']).fetchall() == [('local',)]
        assert db.execute(queries['SLOT'], ('local',)).fetchone()[-3:] == (1,head,0)
        assert db.execute(queries['CHECKPOINT'], ('local',0,4)).fetchone()[-1] == b'init'
        assert db.execute(queries['JOURNAL'], ('local',)).fetchone()[-1] == b'action'
print('SQLite statements: duplicate rejection, rollback, stale head and read-only reopen passed')
