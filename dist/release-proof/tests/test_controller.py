import importlib.util
import pathlib
import hashlib
import json
import tempfile
import unittest
from unittest.mock import patch
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('release_controller', ROOT/'controller/release_controller.py')
controller = importlib.util.module_from_spec(spec)
spec.loader.exec_module(controller)


class ControllerProof(unittest.TestCase):
    def test_exact_check_run_and_app_id_not_plain_status(self):
        policy = {'required_checks': [{'name': 'test', 'app_id': 42}]}
        run = {'name': 'test', 'app': {'id': 42}, 'head_sha': 'a'*40,
               'status': 'completed', 'conclusion': 'success'}
        controller.required_checks_pass(policy, [run], 'a'*40)
        for changed in ({'app': {'id': 43}}, {'head_sha': 'b'*40}, {'conclusion': 'failure'},
                        {'status': 'queued'}, {'name': 'other'}):
            with self.assertRaises(ValueError):
                controller.required_checks_pass(policy, [{**run, **changed}], 'a'*40)
        with self.assertRaises(ValueError):
            controller.required_checks_pass(policy, [{'context': 'test', 'state': 'success'}], 'a'*40)

    def test_provider_precedes_consumer_and_cycles_refused(self):
        declarations = [{'mod_path': 'consumer', 'providers': ['provider']},
                        {'mod_path': 'provider', 'providers': []}]
        self.assertEqual(controller.release_order(declarations), ['provider', 'consumer'])
        declarations[1]['providers'] = ['consumer']
        with self.assertRaises(ValueError):
            controller.release_order(declarations)

    def test_resume_requires_exact_source_and_package(self):
        record = {'request_id': 'r-1', 'source_repo': 'o/r', 'source_commit': 'a'*40,
                  'mod_path': 'provider', 'version': '1.0.0', 'package_digest': 'b'*64}
        controller.verify_resume(record, 'r-1', 'o/r', 'a'*40, 'provider', '1.0.0', 'b'*64)
        for key, value in [('request_id', 'other'), ('source_commit', 'c'*40), ('package_digest', 'd'*64)]:
            args = dict(record)
            args[key] = value
            with self.assertRaises(ValueError):
                controller.verify_resume(record, *[args[field] for field in
                    ('request_id', 'source_repo', 'source_commit', 'mod_path', 'version', 'package_digest')])

    def test_actor_and_workflow_bind_to_protected_run(self):
        config = {'workflow_id': 7, 'controller_repo': 'o/controller', 'default_branch': 'main'}
        run = {'id': 100, 'run_attempt': 1, 'event': 'workflow_dispatch', 'workflow_id': 7,
               'head_repository': {'full_name': 'o/controller'}, 'head_branch': 'main',
               'head_sha': 'a'*40, 'actor': {'id': 42}, 'triggering_actor': {'id': 42}}
        with patch.dict('os.environ', {'GITHUB_RUN_ID': '100', 'GITHUB_RUN_ATTEMPT': '1'}):
            controller.producing_run_matches(config, run, 42, 'a'*40)
            for change in ({'workflow_id': 8}, {'head_sha': 'b'*40}, {'actor': {'id': 43}},
                           {'triggering_actor': {'id': 43}}, {'head_branch': 'tag-main'}):
                with self.assertRaises(ValueError):
                    controller.producing_run_matches(config, {**run, **change}, 42, 'a'*40)

    def test_state_writer_cas_refuses_other_revision(self):
        class Fake:
            def ref_tip(self, repo, ref): return 'tip'
            def commit_files(self, *args): return 'next'
        cfg = {'controller_repo': 'o/controller', 'state_ref': 'refs/heads/state'}
        with self.assertRaises(ValueError):
            controller.write_state(Fake(), cfg, 'tip', {'revision': 1}, {'revision': 3}, {})
        self.assertEqual(controller.write_state(Fake(), cfg, 'tip', {'revision': 1}, {'revision': 2}, {}), 'next')

    def test_credentialed_workflow_has_no_cache_or_source_execution(self):
        workflow = (ROOT/'controller/.github/workflows/watane-release.yml').read_text()
        sections = {name: workflow.split('\n  '+name+':', 1)[1].split('\n  '+next_name+':', 1)[0]
                    for name, next_name in [('admit','prep'), ('prep','publish'), ('publish','deploy')]}
        sections['deploy'] = workflow.split('\n  deploy:', 1)[1]
        self.assertNotIn('environment:', sections['prep'])
        self.assertNotIn('WATANE_STATE_WRITER_TOKEN', sections['prep'])
        self.assertNotIn('WATANE_RELEASE_IDENTITY_B64', sections['prep'])
        for job in ('publish', 'deploy'):
            section = sections[job]
            self.assertNotIn('actions/cache', section)
            self.assertNotIn('source/', section)
        self.assertNotIn('actions/cache', workflow)
        self.assertEqual(sections['publish'].count('WATANE_RELEASE_IDENTITY_B64:'), 1)
        self.assertNotIn('WATANE_RELEASE_IDENTITY_B64:', sections['deploy'])
        # A prep recipe can save a marker tool under any cache key. The fresh
        # credentialed job checks the independent digest before invoking it.
        with tempfile.TemporaryDirectory() as folder:
            marker = pathlib.Path(folder)/'watane-release-sign'
            marker.write_text('#!/bin/sh\necho MARKER_RAN\n')
            config = {'sign_binary': str(marker), 'binary_sha256': {'sign': '0'*64}}
            with self.assertRaisesRegex(ValueError, 'sign binary differs'):
                controller.verify_tools(config)

    def test_exact_source_lock_supplies_direct_provider_only(self):
        key = 'k'*52
        ref = f'{key}/provider@0.1.0'
        extra = f'{key}/other@0.1.0'
        lock = {'format': 1, 'direct': [ref], 'providers': [
            {'release': ref, 'base': f'watane:{key}@https://example.test/', 'entry': 'e'*64, 'package': 'p'*64},
            {'release': extra, 'base': f'watane:{key}@https://example.test/', 'entry': 'f'*64, 'package': 'q'*64}]}
        class Fake:
            def content(self, repo, path, commit, missing_ok=False):
                self_query = (repo, path, commit)
                assert self_query == ('o/source', 'consumer/watane.lock', 'a'*40)
                return json.dumps(lock).encode()
        pins = controller.source_pins(Fake(), 'o/source', 'a'*40, 'consumer')
        self.assertEqual(len(pins), 1)
        self.assertEqual(pins[0]['link'], f'watane:{key}@https://example.test/#provider')

    def test_artifact_digest_and_member_are_exact(self):
        with tempfile.TemporaryDirectory() as folder:
            archive = pathlib.Path(folder)/'artifact.zip'
            with zipfile.ZipFile(archive, 'w') as zip_file:
                zip_file.writestr('package.watane', b'exact package')
            digest = 'sha256:' + hashlib.sha256(archive.read_bytes()).hexdigest()
            self.assertEqual(controller.artifact_package(archive, digest), b'exact package')
            with self.assertRaisesRegex(ValueError, 'digest differs'):
                controller.artifact_package(archive, 'sha256:'+'0'*64)

    def test_control_context_requires_participant_ref_and_protected_main(self):
        config = {'controller_repo': 'o/controller', 'control_ref': 'refs/heads/control',
                  'control_admit_workflow_id': 9, 'default_branch': 'main'}
        event = {'action': 'completed', 'workflow_run': {'conclusion': 'success', 'event': 'push',
            'workflow_id': 9, 'head_repository': {'full_name': 'o/controller'},
            'head_branch': 'control', 'head_sha': 'a'*40,
            'actor': {'id': 42}, 'triggering_actor': {'id': 42}}}
        class Fake:
            def ref_tip(self, repo, ref): return 'a'*40
            def api(self, method, path): return {'protected': True, 'commit': {'sha':'b'*40}}
        with patch.dict('os.environ', {'GITHUB_SHA': 'b'*40}):
            self.assertEqual(controller.control_context(config, Fake(), event)[1:], (42,42))
            bad = json.loads(json.dumps(event))
            bad['workflow_run']['workflow_id'] = 8
            with self.assertRaises(ValueError):
                controller.control_context(config, Fake(), bad)


if __name__ == '__main__':
    unittest.main()
