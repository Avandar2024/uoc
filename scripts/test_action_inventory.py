"""Regression tests for the action inventory CLI, isolated from the working tree."""
import csv
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
CHECKER = Path('scripts/check_action_inventory.py')
INVENTORY = Path('docs/action_inventory.csv')


class ActionInventoryTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for path in (CHECKER, INVENTORY, Path('crates/domain/src/actions.rs'),
                     Path('crates/domain/src/action_catalog.rs'), Path('crates/simulation/src/rules.rs')):
            dest = self.root / path
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, dest)
        handlers = Path('crates/simulation/src/action_rules')
        shutil.copytree(ROOT / handlers, self.root / handlers)

    def check(self, *args):
        return subprocess.run([sys.executable, self.root / CHECKER, *args], cwd=self.root,
                              capture_output=True, text=True, timeout=10)

    def assert_rejected(self, method, field, replacement, *other_methods):
        path = self.root / INVENTORY
        with path.open(newline='') as file:
            rows = list(csv.DictReader(file))
        by_method = {row['method']: row for row in rows}
        if other_methods:
            other, = other_methods
            by_method[other][field] = by_method[method][field]
        by_method[method][field] = replacement
        with path.open('w', newline='') as file:
            writer = csv.DictWriter(file, fieldnames=rows[0].keys())
            writer.writeheader()
            writer.writerows(rows)
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        for affected in (method, *other_methods):
            self.assertIn(f'{affected}: catalog ', result.stdout)

    def test_unmodified_catalog_passes(self):
        result = self.check()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_source_check_detects_signature_drift(self):
        with (self.root / INVENTORY).open(newline='') as file:
            rows = list(csv.DictReader(file))
        lines = [''] * max(int(r['legacy_source_line']) for r in rows)
        lines[0] = 'class Game(Gamelike):'
        catalog = (self.root / 'crates/domain/src/action_catalog.rs').read_text()
        phases = dict(re.findall(r'source_method: "(\w+)",[^{}]*?phase: ActionPhaseFamily::(\w+)', catalog))
        decorators = {'PlayingOnly': '@action', 'DeploymentOnly': '@deployment_phase',
                      'DeploymentOrPlaying': '@action_and_deployment'}
        for row in rows:
            if row['method'] not in ('action_debug_end_game', 'action_start_turn'):
                lines[int(row['legacy_source_line']) - 2] = '    ' + decorators[phases[row['method']]]
            lines[int(row['legacy_source_line']) - 1] = f"    def {row['method']}({row['parameters']}):"
        source = self.root / 'reference.py'
        source.write_text('\n'.join(lines))
        self.assertEqual(self.check('--source', source).returncode, 0)
        original = source.read_text()
        extra = '\n    def action_new(self):\n        pass\n'
        source.write_text(original + '\nclass Other:' + extra)
        self.assertEqual(self.check('--source', source).returncode, 0)
        source.write_text(original + extra + '    def action_start_turn(self, complete=True):\n        pass\n')
        result = self.check('--source', source)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_new: unlisted source action', result.stdout)
        self.assertIn('action_start_turn: duplicate source definitions', result.stdout)
        source.write_text(original.replace('@action_and_deployment\n    def action_set_trucks',
                                           '@action\n    def action_set_trucks'))
        result = self.check('--source', source)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_set_trucks: source decorator requires PlayingOnly', result.stdout)
        source.write_text(original.replace('complete=False', 'complete=True'))
        result = self.check('--source', source)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_start_turn: source definition mismatch at line 861', result.stdout)

    def test_swapped_lines(self):
        self.assert_rejected('deployment_start', 'legacy_source_line', '851', 'deployment_end')

    def test_debug_action_cannot_select_regular_metadata(self):
        path = self.root / 'crates/domain/src/actions.rs'
        text = path.read_text().replace('=> ActionKind::DebugEndGame,', '=> ActionKind::EndGame,')
        path.write_text(text)
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('GameAction::DebugEndGame maps to ActionKind::EndGame', result.stdout)

    def test_swapped_spec_lookup_slots(self):
        path = self.root / 'crates/domain/src/action_catalog.rs'
        text = path.read_text().replace('Self::EndGame => &ACTION_SPECS[6]',
                                        'Self::EndGame => &ACTION_SPECS[8]')
        path.write_text(text.replace('Self::DebugEndGame => &ACTION_SPECS[8]',
                                     'Self::DebugEndGame => &ACTION_SPECS[6]'))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("ActionKind::DebugEndGame: slot 6 contains 'EndGame'", result.stdout)
        self.assertIn("ActionKind::EndGame: slot 8 contains 'DebugEndGame'", result.stdout)

    def test_access_policy_is_bound_to_the_source_method(self):
        path = self.root / 'crates/domain/src/action_catalog.rs'
        original = path.read_text()
        # Swap one regular and one privileged entry: totals stay unchanged.
        path.write_text(original.replace('ActionAccess::TrustedDebug,', 'SWAP_ACCESS,', 1)
                        .replace('ActionAccess::PlayerOrAi,', 'ActionAccess::TrustedDebug,', 1)
                        .replace('SWAP_ACCESS,', 'ActionAccess::PlayerOrAi,', 1))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_debug_end_game: expected ActionAccess::TrustedDebug', result.stdout)
        self.assertIn('deployment_start: expected ActionAccess::PlayerOrAi', result.stdout)

    def test_swapped_handler_parameters(self):
        path = self.root / 'crates/simulation/src/action_rules/combat.rs'
        source = path.read_text()
        path.write_text(re.sub(r'(att|dfe)_id:', lambda m: '_dfe_id:' if m[1] == 'att'
                               else '_att_id:', source))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_combat: handler parameters', result.stdout)

    def test_dispatch_preserves_argument_identity(self):
        path = self.root / 'crates/simulation/src/rules.rs'
        original = path.read_text()
        for before, after, diagnostic in [
            ('command, att_id, dfe_id)', 'command, dfe_id, att_id)', 'expected dispatcher arguments'),
            ('command, att_id, dfe_id)', 'command, att_id, att_id)', 'expected dispatcher arguments'),
            ('Combat { att_id, dfe_id }', 'Combat { att_id: dfe_id, dfe_id: att_id }',
             'Combat must bind fields directly'),
        ]:
            with self.subTest(after=after):
                path.write_text(original.replace(before, after, 1))
                result = self.check()
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn(f'action_combat: {diagnostic}', result.stdout)

    def test_undecorated_phase_policy_without_reference_file(self):
        path = self.root / 'crates/domain/src/action_catalog.rs'
        original = path.read_text()
        for method, phase in [('action_start_turn', 'StartTurnOnly'),
                              ('action_debug_end_game', 'PlayingOnly')]:
            with self.subTest(method=method):
                head, tail = original.split(f'source_method: "{method}"', 1)
                path.write_text(head + f'source_method: "{method}"' +
                                tail.replace('::' + phase, '::DeploymentOnly', 1))
                result = self.check()
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn(f'{method}: project policy requires {phase}', result.stdout)

    def test_swapped_dispatch_targets(self):
        path = self.root / 'crates/simulation/src/rules.rs'
        deploy = 'action_rules::logistics::action_deploy_truck'
        reorganize = 'action_rules::logistics::action_reorg_truck'
        rules = path.read_text().replace(deploy, '__SWAP__')
        path.write_text(rules.replace(reorganize, deploy).replace('__SWAP__', reorganize))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("DeployTruck: dispatcher calls 'action_reorg_truck'", result.stdout)
        self.assertIn("ReorganizeTruck: dispatcher calls 'action_deploy_truck'", result.stdout)

    def test_stub_cannot_hide_extra_behavior_before_named_error(self):
        path = self.root / 'crates/simulation/src/action_rules/reinforcements.rs'
        marker = 'Err(SimulationError::NotImplemented("action_transfer"))'
        path.write_text(path.read_text().replace(marker, 'if true { panic!() }\n    ' + marker))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('action_transfer: unported handler is not an unconditional stub', result.stdout)

    def test_completed_handlers_cannot_revert_to_named_stubs(self):
        for module, methods in [
            ('combat', ['action_combat', 'action_pindown', 'action_assault_crossing',
                        'action_set_piece_attack', 'action_suppressive_fire', 'action_naval_assault']),
            ('air_naval_support', ['action_air_attack', 'action_saturation_strike',
                                   'action_flying_artillery', 'action_naval_bombardment']),
            ('deployment', ['deployment_store_deploy_to_unit', 'action_elite_store_deploy_to_unit']),
            ('logistics', ['action_deploy_truck', 'action_reorg_truck', 'action_set_trucks',
                           'action_air_supply', 'action_motor_pool', 'action_supply_dump']),
            ('headquarters', ['action_hq_upgrade', 'action_entrenchment', 'action_no_retreat',
                              'action_rearguard', 'action_elastic_defense']),
            ('infrastructure', ['action_bridge_create', 'action_bridge_repair']),
            ('movement', ['action_enroute_unit']),
        ]:
            path = self.root / f'crates/simulation/src/action_rules/{module}.rs'
            source = path.read_text()
            for method in methods:
                with self.subTest(method=method):
                    start = source.index('{', source.index(f'fn {method}('))
                    end = source.index('\n}', start)
                    path.write_text(source[:start + 1] +
                                    f'\n    Err(SimulationError::NotImplemented("{method}"))' +
                                    source[end:])
                    result = self.check()
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertIn(f'{method}: port reverted to an unconditional stub', result.stdout)
            path.write_text(source)

    def test_swapped_stub_labels(self):
        path = self.root / 'crates/simulation/src/action_rules/reinforcements.rs'
        deploy, reorganize = '"action_transfer"', '"action_security_unit"'
        text = path.read_text().replace(deploy, '__SWAP__')
        path.write_text(text.replace(reorganize, deploy).replace('__SWAP__', reorganize))
        result = self.check()
        self.assertEqual(result.returncode, 1, result.stderr)
        for name in ('action_transfer', 'action_security_unit'):
            self.assertIn(f'{name}: unexpected NotImplemented labels', result.stdout)

    def test_changed_default(self):
        self.assert_rejected('action_start_turn', 'parameters', 'self, complete=True')

    def test_reordered_parameters(self):
        self.assert_rejected('action_move', 'parameters', 'self, route, unit_id')


if __name__ == '__main__':
    unittest.main()
