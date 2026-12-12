import importlib.util
import pathlib
import hashlib
import io
import json
import os
import shutil
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('release_controller', ROOT/'controller/release_controller.py')
controller = importlib.util.module_from_spec(spec)
spec.loader.exec_module(controller)
tools_spec = importlib.util.spec_from_file_location('download_tools', ROOT/'controller/download_tools.py')
download_tools = importlib.util.module_from_spec(tools_spec)
tools_spec.loader.exec_module(download_tools)


class ReleasedToolsProof(unittest.TestCase):
    def archive_config(self, root, extra=None):
        archive = root/'release.tar.gz'
        members = [('bin/watane-dev', b'dev'),
                   ('share/watane-dev/vendor/crate/Cargo.toml', b'crate')]
        members += extra or []
        with tarfile.open(archive, 'w:gz') as tar:
            for name, data in members:
                member = tarfile.TarInfo('release/'+name)
                member.size = len(data)
                tar.addfile(member, io.BytesIO(data))
        return {'tool_archive': {'url': archive.as_uri(), 'root': 'release',
                                 'sha256': hashlib.sha256(archive.read_bytes()).hexdigest()},
                'binary_sha256': {'dev': hashlib.sha256(b'dev').hexdigest(),
                                  'sign': '0'*64}}

    def in_fresh_job(self, root, config, wanted, error=None):
        with tempfile.TemporaryDirectory(dir=root) as folder:
            work = pathlib.Path(folder)
            old = os.getcwd(); os.chdir(work)
            try:
                if error is None:
                    download_tools.install(config, wanted)
                    return work.joinpath('tools/watane-dev').read_bytes()
                with self.assertRaisesRegex(error[0], error[1]):
                    download_tools.install(config, wanted)
                self.assertFalse(work.joinpath('tools').exists())
            finally: os.chdir(old)

    def test_archive_and_each_binary_digest_checked_before_install(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            config = self.archive_config(root)
            self.assertEqual(self.in_fresh_job(root, config, ['dev']), b'dev')
            config['binary_sha256']['dev'] = '0'*64
            self.in_fresh_job(root, config, ['dev'], (ValueError, 'binary SHA-256 differs'))
            config['binary_sha256']['dev'] = hashlib.sha256(b'dev').hexdigest()
            self.in_fresh_job(root, config, ['sign'], (KeyError, 'watane-release-sign'))
            config['tool_archive']['sha256'] = '0'*64
            self.in_fresh_job(root, config, ['dev'], (ValueError, 'archive SHA-256 differs'))
            config['binary_sha256']['dev'] = 'SET_FROM_RELEASE'
            self.in_fresh_job(root, config, ['dev'], (ValueError, 'pinned SHA-256'))

    def test_absolute_vendor_member_refused_before_any_file_is_written(self):
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            outside = root/'escaped'
            config = self.archive_config(root, [('share/watane-dev/vendor/'+str(outside), b'escape')])
            self.in_fresh_job(root, config, ['dev'], (ValueError, 'unsafe vendor member'))
            self.assertFalse(outside.exists())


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
        self.assertEqual(controller.pending_resume_mode({'signed_entry_hex': None}), 'sign')
        self.assertEqual(controller.pending_resume_mode({'signed_entry_hex': 'ab'}), 'signed')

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
        class Moved(Fake):
            def ref_tip(self, repo, ref): return 'moved'
        with self.assertRaisesRegex(ValueError, 'tip or revision'):
            controller.write_state(Moved(), cfg, 'tip', {'revision': 1}, {'revision': 2}, {})
        self.assertEqual(controller.write_state(Fake(), cfg, 'tip', {'revision': 1}, {'revision': 2}, {}), 'next')

    def test_credentialed_workflow_has_no_cache_or_source_execution(self):
        workflow = (ROOT/'controller/.github/workflows/watane-release.yml').read_text()
        sections = {name: workflow.split('\n  '+name+':', 1)[1].split('\n  '+next_name+':', 1)[0]
                    for name, next_name in [('admit','prep'), ('prep','sign'), ('sign','deploy')]}
        sections['deploy'] = workflow.split('\n  deploy:', 1)[1]
        self.assertNotIn('environment:', sections['prep'])
        self.assertIn('permissions: {contents: read}', sections['prep'])
        self.assertIn('repository: ${{ inputs.source_repo }}', sections['prep'])
        self.assertNotIn('ref: main', workflow)
        self.assertEqual(workflow.count('ref: ${{ github.sha }}'), 3)
        self.assertNotIn('WATANE_STATE_WRITER_TOKEN', sections['prep'])
        self.assertNotIn('WATANE_RELEASE_IDENTITY_B64', sections['prep'])
        for job in ('sign', 'deploy'):
            section = sections[job]
            self.assertNotIn('actions/cache', section)
            self.assertNotIn('source/', section)
        self.assertNotIn('actions/cache', workflow)
        self.assertEqual(sections['sign'].count('WATANE_RELEASE_IDENTITY_B64:'), 1)
        self.assertNotIn('WATANE_RELEASE_IDENTITY_B64:', sections['deploy'])
        self.assertIn('permissions: {contents: write, actions: read, checks: read}', sections['sign'])
        self.assertIn('permissions: {contents: write, actions: read, pages: write}', sections['deploy'])
        for token in ('WATANE_STATE_WRITER_TOKEN', 'WATANE_SITE_TOKEN',
                      'WATANE_SOURCE_TAG_TOKEN', 'WATANE_DISPATCH_APP_KEY'):
            self.assertNotIn(token, workflow)
        dispatch = (ROOT/'controller/.github/workflows/dispatch-proof.yml').read_text()
        self.assertIn('GH_TOKEN: ${{ github.token }}', dispatch)
        self.assertIn('permissions: {contents: read, actions: write}', dispatch)
        self.assertNotIn('environment:', dispatch)
        self.assertNotIn('create-github-app-token', dispatch)
        manage = (ROOT/'controller/.github/workflows/watane-control-manage.yml').read_text()
        self.assertIn('permissions: {contents: write, actions: read}', manage)
        # A prep recipe can save a marker tool under any cache key. The fresh
        # credentialed job checks the independent digest before invoking it.
        with tempfile.TemporaryDirectory() as folder:
            marker = pathlib.Path(folder)/'watane-release-sign'
            marker.write_text('#!/bin/sh\necho MARKER_RAN\n')
            config = {'sign_binary': str(marker), 'binary_sha256': {'sign': '0'*64}}
            with self.assertRaisesRegex(ValueError, 'sign binary differs'):
                controller.verify_tools(config)

    def test_regress_S441_seed_command_reads_disposable_identity(self):
        readme = (ROOT/'README.md').read_text()
        block = readme.split('gh secret set WATANE_RELEASE_IDENTITY_B64', 1)[0].rsplit('```sh', 1)[1]
        self.assertNotIn('$HOME/.watane/', block)
        self.assertIn('"$PROOF_HOME/log/identity.key"', block)

    def test_regress_S441_deploy_runs_on_resume_when_prep_skipped(self):
        workflow = (ROOT/'controller/.github/workflows/watane-release.yml').read_text()
        deploy = workflow.split('\n  deploy:', 1)[1]
        self.assertIn("if: ${{ !cancelled() && needs.sign.result == 'success' }}", deploy)

    def test_regress_S441_pin_consumer_runs_without_local_tools(self):
        with tempfile.TemporaryDirectory() as folder:
            copy = pathlib.Path(folder)/'controller'
            shutil.copytree(ROOT/'controller', copy, ignore=shutil.ignore_patterns('tools', '__pycache__'))
            spec = importlib.util.spec_from_file_location('pin_consumer', copy/'pin_consumer.py')
            pin = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(pin)
            key = 'a'*52
            pin.pin({'mod_path': 'provider',
                     'source_repo': 'civic-tech-pioneer/watane-release-proof-controller',
                     'reference': f'{key}/provider@0.1.0',
                     'link': f'watane:{key}@https://civic-tech-pioneer.github.io/watane-release-proof-controller/#provider',
                     'entry': 'e'*64, 'package_digest': 'p'*64})
            lock = json.loads((copy/'consumer/watane.lock').read_text())
            self.assertEqual(lock['watane']['version'], '0.1.5-rc.3')
            self.assertFalse((copy/'tools').exists())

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
            self.assertEqual(controller.artifact_package(archive, digest[7:]), b'exact package')
            with self.assertRaisesRegex(ValueError, 'digest differs'):
                controller.artifact_package(archive, 'sha256:'+'0'*64)
            for bad in (digest + '0', 'SHA256:' + digest[7:], 'sha256:' + digest, 'not-a-digest', None):
                with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, 'digest differs'):
                    controller.artifact_package(archive, bad)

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


class ReviewRoundOne(unittest.TestCase):
    def test_stale_cdn_head_is_retried(self):
        class Site:
            def api(self, *args, **kwargs): return {'status': 'built', 'commit': 't'}
        class Result:
            def __init__(self, code, error=''):
                self.returncode, self.stderr = code, error
        fetches = iter([Result(3, 'watane-fetch: unknown release k/mod@1.0.1'), Result(0)])
        controller.wait_for_public(Site(), {'site_repo':'o/s', 'fetch_binary':'f'}, 't',
            {'reference':'k/mod@1.0.1', 'link':'l', 'entry':'e'*64, 'package_digest':'p'*64},
            fetch=lambda command: next(fetches), sleep=lambda seconds: None, attempts=3)

    def test_signed_entry_and_site_predecessor_guards(self):
        pending = {'seq': 2, 'body_hex': 'ab', 'prev': 'old', 'time': 100}
        state = {'channel': 'participant'}
        entry = {'kind': 'release', 'seq': 2, 'body_hex': 'ab', 'prev': 'old', 'time': 100,
                 'author': 'participant'}
        self.assertTrue(controller.signed_entry_matches(entry, pending, state))
        self.assertFalse(controller.signed_entry_matches({**entry, 'author': 'attacker'}, pending, state))
        self.assertTrue(controller.site_predecessor_matches(b'prior', b'entry', b'prior', 2))
        self.assertFalse(controller.site_predecessor_matches(b'attacker', b'entry', b'prior', 2))
        self.assertFalse(controller.site_predecessor_matches(None, b'entry', b'prior', 2))

    def test_config_allowlist_and_control_actor_guards(self):
        policy = [{'source_repo': 'o/source'}]
        self.assertTrue(controller.allowlist_matches(policy, list(policy)))
        self.assertFalse(controller.allowlist_matches(policy, [{'source_repo': 'o/other'}]))
        request = {'participant_actor_id': 42}
        self.assertTrue(controller.control_actor_matches(42, 42, 42, None, request))
        self.assertFalse(controller.control_actor_matches(42, 43, 42, None, request))
        self.assertFalse(controller.control_actor_matches(42, 42, 43, {'participant_actor_id': 42}, request))

    def test_pages_waits_for_exact_build_and_retries_only_behind(self):
        class Site:
            calls = 0
            def api(self, method, path, missing_ok=False):
                self.calls += 1
                return {'status': 'building' if self.calls == 1 else 'built', 'commit': 'site-tip'}
        class Result:
            def __init__(self, code, stderr=''):
                self.returncode, self.stderr = code, stderr
        fetches = iter([Result(3, 'watane-fetch: unknown release k/mod@1.0.1'),
                        Result(3, 'watane-fetch: site does not serve the current head'),
                        Result(3, 'watane-fetch: not found: entry'), Result(0)])
        calls = []
        config = {'site_repo': 'o/site', 'fetch_binary': 'fetch'}
        record = {'reference': 'key/mod@1.0.0', 'link': 'watane:key@https://example.test/#mod',
                  'entry': 'e'*64, 'package_digest': 'p'*64}
        controller.wait_for_public(Site(), config, 'site-tip', record,
            fetch=lambda command: next(fetches), sleep=lambda seconds: calls.append(seconds), attempts=5)
        self.assertEqual(calls, [30, 30, 30, 30])
        transient = iter([Result(3, 'watane-fetch: HTTP 503 from site'),
                          Result(3, 'watane-fetch: request timed out'), Result(0)])
        controller.wait_for_public(Site(), config, 'site-tip', record,
            fetch=lambda command: next(transient), sleep=lambda seconds: None, attempts=4)
        with self.assertRaisesRegex(ValueError, 'refused'):
            controller.wait_for_public(Site(), config, 'site-tip', record,
                fetch=lambda command: Result(4, 'watane-fetch: bad signature'), sleep=lambda seconds: None, attempts=3)
        with self.assertRaisesRegex(ValueError, 'refused'):
            controller.wait_for_public(Site(), config, 'site-tip', record,
                fetch=lambda command: Result(4, 'watane-fetch: package hash differs'), sleep=lambda seconds: None, attempts=3)
        class WrongBuild:
            def api(self, method, path, missing_ok=False):
                return {'status': 'built', 'commit': 'other-tip'}
        with self.assertRaisesRegex(ValueError, 'did not reach the pushed commit'):
            controller.wait_for_public(WrongBuild(), config, 'site-tip', record,
                fetch=lambda command: self.fail('must not fetch wrong Pages commit'),
                sleep=lambda seconds: None, attempts=1)
        class ErroredBuild:
            def api(self, method, path, missing_ok=False):
                return {'status': 'errored', 'commit': 'site-tip'}
        with self.assertRaisesRegex(ValueError, 'Pages build failed'):
            controller.wait_for_public(ErroredBuild(), config, 'site-tip', record,
                fetch=lambda command: self.fail('must not fetch failed Pages build'),
                sleep=lambda seconds: None, attempts=1)

    def test_errored_pages_build_of_older_commit_keeps_waiting(self):
        config = {'site_repo': 'o/site', 'fetch_binary': 'fetch'}
        record = {'reference': 'key/mod@1.0.0', 'link': 'watane:key@https://example.test/#mod',
                  'entry': 'entry', 'package_digest': 'a'*64}
        class OlderErroredBuild:
            def api(self, method, path, missing_ok=False):
                return {'status': 'errored', 'commit': 'older-tip'}
        with self.assertRaisesRegex(ValueError, 'did not reach the pushed commit'):
            controller.wait_for_public(OlderErroredBuild(), config, 'site-tip', record,
                fetch=lambda command: self.fail('must not fetch an older Pages build'),
                sleep=lambda seconds: None, attempts=1)

    def test_protected_admission_compares_source_tip_sha_not_branch_name(self):
        policy = {'source_repo': 'o/source', 'mod_path': 'provider', 'protected_branch': 'main',
                  'required_checks': [{'name': 'test', 'app_id': 42}], 'dispatch_actor_ids': [7]}
        config = {'sources': [policy], 'controller_repo': 'o/controller', 'default_branch': 'main',
                  'workflow_id': 9}
        class API:
            seen = []
            def api(self, method, path):
                self.seen.append(path)
                if 'actions/runs/' in path:
                    return {'id': 100, 'run_attempt': 1, 'event': 'workflow_dispatch', 'workflow_id': 9,
                            'head_repository': {'full_name': 'o/controller'}, 'head_branch': 'main',
                            'head_sha': 'w'*40, 'actor': {'id': 7}, 'triggering_actor': {'id': 7}}
                if path == 'repos/o/controller/branches/main':
                    return {'protected': True, 'commit': {'sha': 'w'*40}}
                if path == 'repos/o/source/branches/main':
                    return {'protected': True, 'commit': {'sha': 'b'*40}}
                if '/compare/' in path: return {'status': 'ahead'}
                if '/check-runs?' in path:
                    return {'total_count': 1, 'check_runs': [{'name': 'test', 'app': {'id': 42},
                        'head_sha': 'a'*40, 'status': 'completed', 'conclusion': 'success'}]}
                raise AssertionError(path)
            def content(self, repo, path, commit): return b'package mods:provider@1.0.0;'
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            (root/'.github').mkdir()
            (root/'.github/watane-release-allowlist.json').write_text(json.dumps([policy]))
            import os
            old = os.getcwd()
            os.chdir(root)
            try:
                with patch.dict(os.environ, {'GITHUB_RUN_ID': '100', 'GITHUB_RUN_ATTEMPT': '1', 'GITHUB_SHA': 'w'*40}):
                    api = API()
                    controller.protected_admission(api, config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    self.assertIn('repos/o/source/compare/'+'a'*40+'...'+'b'*40, api.seen)
                    class WrongTip(API):
                        def api(self, method, path):
                            value = super().api(method, path)
                            if path == 'repos/o/controller/branches/main':
                                return {'protected': True, 'commit': {'sha': 'tag-main'}}
                            return value
                    with self.assertRaisesRegex(ValueError, 'protected default branch tip'):
                        controller.protected_admission(WrongTip(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    with self.assertRaises(ValueError):
                        controller.protected_admission(api, config, 'o/source', 'a'*40, 'provider', '2.0.0')
                    (root/'.github/watane-release-allowlist.json').write_text(json.dumps([{**policy, 'dispatch_actor_ids':[8]}]))
                    with self.assertRaisesRegex(ValueError, 'allowlist differs'):
                        controller.protected_admission(API(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    (root/'.github/watane-release-allowlist.json').write_text(json.dumps([policy]))
                    class WrongActor(API):
                        def api(self, method, path):
                            value = super().api(method, path)
                            if 'actions/runs/' in path:
                                value['actor'] = {'id': 8}
                                value['triggering_actor'] = {'id': 8}
                            return value
                    with self.assertRaisesRegex(ValueError, 'actor not authorized'):
                        controller.protected_admission(WrongActor(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    class WrongTrigger(API):
                        def api(self, method, path):
                            value = super().api(method, path)
                            if 'actions/runs/' in path:
                                value['triggering_actor'] = {'id': 8}
                            return value
                    with self.assertRaisesRegex(ValueError, 'actor not authorized'):
                        controller.protected_admission(WrongTrigger(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    class UnprotectedSource(API):
                        def api(self, method, path):
                            value = super().api(method, path)
                            if path == 'repos/o/source/branches/main': value['protected'] = False
                            return value
                    with self.assertRaisesRegex(ValueError, 'source branch is not protected'):
                        controller.protected_admission(UnprotectedSource(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
                    for status in ('behind', 'diverged'):
                        class WrongComparison(API):
                            def api(self, method, path):
                                value = super().api(method, path)
                                if '/compare/' in path: value['status'] = status
                                return value
                        with self.assertRaisesRegex(ValueError, 'not on protected release branch'):
                            controller.protected_admission(WrongComparison(), config, 'o/source', 'a'*40, 'provider', '1.0.0')
            finally:
                os.chdir(old)

class ParticipantInputProof(unittest.TestCase):
    def test_prepare_control_ignores_stray_files_and_preserves_output(self):
        import sys
        spec = importlib.util.spec_from_file_location('prepare_control', ROOT/'controller/prepare_control.py')
        prepare = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(prepare)
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            (root/'entries').mkdir()
            (root/'entries/.DS_Store').write_text('junk')
            (root/'entries/0').write_bytes(b'entry')
            self.assertEqual(prepare.entries(root), [b'entry'.hex()])
            (root/'packages').mkdir()
            (root/'packages/.DS_Store').write_text('junk')
            (root/'packages'/('a'*64)).write_bytes(b'package')
            self.assertEqual(list(prepare.packages(root)), ['a'*64])
            output = root/'request.json'
            with patch.object(sys, 'argv', ['prepare_control.py', 'take', '--holder', 'mac',
                                           '--generation', '0', '--revision', '1', '--output', str(output)]):
                prepare.main()
            self.assertEqual(json.loads(output.read_text())['generation'], 0)
            with patch.object(sys, 'argv', ['prepare_control.py', 'take', '--holder', 'mac',
                                           '--generation', '0', '--revision', '1', '--output', str(output)]):
                with self.assertRaises(FileExistsError): prepare.main()
            for kind in ('pause', 'take'):
                with patch.object(sys, 'argv', ['prepare_control.py', kind, '--holder', 'mac',
                                               '--generation', '0', '--output', str(root/'new.json')]):
                    with self.assertRaises(SystemExit): prepare.main()

class DeploymentResumeProof(unittest.TestCase):
    def test_deploy_retry_reuses_committed_bytes_without_tag(self):
        request = 'r-' + 'a'*24
        digest = 'b'*64
        record = {'request_id': request, 'seq': 1, 'source_repo': 'o/source',
                  'source_commit': 'c'*40, 'reference': 'key/mod@1.0.0', 'link': 'watane:key@https://example.test/#mod',
                  'entry': 'e'*64, 'package_digest': digest, 'source': True}
        cfg = {'controller_repo': 'o/controller', 'state_ref': 'refs/heads/state',
               'site_repo': 'o/site', 'site_ref': 'refs/heads/gh-pages'}
        class Read:
            def content(self, repo, path, tip, missing_ok=False):
                if path.startswith('requests/'): return controller.canonical(record)
                if path == 'entries/1': return b'entry'
                if path == 'entries/0': return b'prior'
                if path.startswith('packages/'): return b'package'
                raise AssertionError(path)
        class Site:
            tip = 'old-tip'
            head = b'prior'
            commits = 0
            builds = 0
            def ref_tip(self, repo, ref): return self.tip
            def api(self, method, path):
                assert (method, path) == ('POST', 'repos/o/site/pages/builds')
                self.builds += 1
            def content(self, repo, path, tip, missing_ok=False):
                if path == 'head': return self.head
                if self.commits and path == 'entries/1': return b'entry'
                if self.commits and path == 'packages/' + digest: return b'package'
                return None
            def commit_files(self, repo, ref, tip, files, message):
                self.commits += 1
                self.tip = 'new-tip'
                self.head = files['head']
                return self.tip
        site = Site()
        with tempfile.TemporaryDirectory() as folder:
            import os
            old = os.getcwd(); os.chdir(folder)
            try:
                with patch.object(controller, 'verify_tools'), patch.object(controller, 'load_state',
                     return_value=('state-tip', {'head': {'seq': 2}})), patch.object(controller, 'wait_for_public') as public:
                    site.head = b'attacker'
                    with self.assertRaisesRegex(ValueError, 'protected predecessor'):
                        controller.process_deploy(cfg, Read(), site, request)
                    self.assertEqual(site.commits, 0)
                    site.head = b'prior'
                    controller.process_deploy(cfg, Read(), site, request)
                    controller.process_deploy(cfg, Read(), site, request)
                    self.assertEqual(site.commits, 1)
                    self.assertEqual(site.builds, 2)
                    self.assertEqual(public.call_count, 2)
            finally: os.chdir(old)


class StateTransitionProof(unittest.TestCase):
    def test_regress_S455_reserve_saves_github_digest_spelling(self):
        # dist TECHNICAL 5.2.1: the signer reads `sha256:` plus lowercase hex.
        from types import SimpleNamespace
        request, digest = 'r-' + 'a'*24, 'B'*64
        state = {'mode': {'kind': 'unattended'}, 'pending': None, 'head': None,
                 'site': 'https://example.test/', 'revision': 1}
        args = SimpleNamespace(request_id=request, resume=False, source_repo='o/source',
            source_commit='a'*40, mod_path='provider', version='1.0.0', artifact_id=42,
            artifact_digest=digest, artifact_name='package')
        class API:
            def content(self, repo, path, tip, missing_ok=False): return None
            def api(self, method, path):
                return {'workflow_run': {'id': 100}, 'expired': False,
                        'digest': 'sha256:' + digest.lower(), 'name': 'package'}
        with tempfile.TemporaryDirectory() as folder:
            old = os.getcwd(); os.chdir(folder)
            try:
                with patch.dict(os.environ, {'GITHUB_RUN_ID':'100', 'GITHUB_RUN_ATTEMPT':'1'}), \
                    patch.object(controller, 'verify_tools'), patch.object(controller, 'protected_admission'), \
                    patch.object(controller, 'load_state', return_value=('tip', state)), \
                    patch.object(controller, 'download_artifact', side_effect=lambda a, r, i, o: o.write_bytes(b'zip')), \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'history_at', return_value=[]), \
                    patch.object(controller, 'source_pins', return_value=[]), \
                    patch.object(controller, 'inspect_package', return_value={'package_digest':'c'*64,'body_hex':'ab'}), \
                    patch.object(controller, 'write_state', return_value='new-tip') as write_mock:
                    controller.process_reserve({'controller_repo': 'o/controller'}, API(), args)
                self.assertEqual(write_mock.call_args.args[4]['pending']['artifact_digest'], 'sha256:' + 'b'*64)
            finally: os.chdir(old)

    def test_new_reserve_accepts_upload_digest_and_refuses_mismatch(self):
        from types import SimpleNamespace
        request = 'r-' + 'a'*24
        digest = 'b'*64
        state = {'mode': {'kind': 'unattended'}, 'pending': None, 'head': None,
                 'site': 'https://example.test/', 'revision': 1}
        cfg = {'controller_repo': 'o/controller'}
        args = SimpleNamespace(request_id=request, resume=False, source_repo='o/source',
            source_commit='a'*40, mod_path='provider', version='1.0.0', artifact_id=42,
            artifact_digest=digest, artifact_name='package')
        class API:
            def content(self, repo, path, tip, missing_ok=False): return None
            def api(self, method, path):
                return {'workflow_run': {'id': 100}, 'expired': False,
                        'digest': 'sha256:' + digest, 'name': 'package'}
        with tempfile.TemporaryDirectory() as folder:
            old = os.getcwd(); os.chdir(folder)
            try:
                def download(api, repo, artifact_id, output): output.write_bytes(b'zip')
                with patch.dict(os.environ, {'GITHUB_RUN_ID':'100', 'GITHUB_RUN_ATTEMPT':'1'}), \
                    patch.object(controller, 'verify_tools'), patch.object(controller, 'protected_admission'), \
                    patch.object(controller, 'load_state', return_value=('tip', state)), \
                    patch.object(controller, 'download_artifact', side_effect=download) as download_mock, \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'history_at', return_value=[]), \
                    patch.object(controller, 'source_pins', return_value=[]), \
                    patch.object(controller, 'inspect_package', return_value={'package_digest':'c'*64,'body_hex':'ab'}), \
                    patch.object(controller, 'write_state', return_value='new-tip') as write_mock:
                    controller.process_reserve(cfg, API(), args)
                    self.assertEqual(write_mock.call_args.args[4]['pending']['artifact_digest'], 'sha256:' + digest)
                    self.assertEqual(json.loads((pathlib.Path('.release-work')/request/'handoff.json').read_text())['mode'], 'sign')
                    download_mock.reset_mock()
                    args.artifact_digest = 'c'*64
                    with self.assertRaisesRegex(ValueError, 'artifact provenance or digest differs'):
                        controller.process_reserve(cfg, API(), args)
                    download_mock.assert_not_called()
                    args.artifact_digest = digest
                    for change in ({'workflow_run': {'id': 101}}, {'expired': True}):
                        with self.subTest(artifact_change=change):
                            class WrongArtifact(API):
                                def api(self, method, path):
                                    return {**super().api(method, path), **change}
                            with self.assertRaisesRegex(ValueError, 'artifact provenance or digest differs'):
                                controller.process_reserve(cfg, WrongArtifact(), args)
                            download_mock.assert_not_called()
                    for malformed in ('SHA256:' + digest, 'md5:xyz' + digest,
                                      'sha256:' + digest + 'a', None, digest,
                                      'sha256:' + digest.upper()):
                        with self.subTest(api_digest=malformed):
                            class Malformed(API):
                                def api(self, method, path):
                                    return {'workflow_run': {'id': 100}, 'expired': False,
                                            'digest': malformed, 'name': 'package'}
                            with self.assertRaisesRegex(ValueError, 'artifact provenance or digest differs'):
                                controller.process_reserve(cfg, Malformed(), args)
                            download_mock.assert_not_called()
            finally: os.chdir(old)

    def test_committed_resume_skips_artifact_and_signer(self):
        request = 'r-' + 'a'*24
        record = {'request_id': request, 'source_repo': 'o/source', 'source_commit': 'a'*40,
                  'mod_path': 'provider', 'version': '1.0.0', 'package_digest': 'c'*64}
        class API:
            def content(self, repo, path, tip, missing_ok=False): return controller.canonical(record)
            def api(self, *args): raise AssertionError('committed resume must not open artifact')
        from types import SimpleNamespace
        args = SimpleNamespace(request_id=request, resume=True, source_repo='o/source',
            source_commit='a'*40, mod_path='provider', version='1.0.0')
        with tempfile.TemporaryDirectory() as folder:
            import os
            old = os.getcwd(); os.chdir(folder)
            try:
                with patch.object(controller, 'verify_tools'), patch.object(controller, 'protected_admission'), \
                     patch.object(controller, 'load_state', return_value=('tip', {})):
                    controller.process_reserve({'controller_repo':'o/controller'}, API(), args)
                    self.assertEqual(json.loads((pathlib.Path('.release-work')/request/'handoff.json').read_text())['mode'], 'committed')
            finally: os.chdir(old)

    def test_reserved_signature_resumes_without_signing_again(self):
        request = 'r-' + 'a'*24
        pending = {'request_id': request, 'source_repo': 'o/source', 'source_commit': 'a'*40,
                   'mod_path': 'provider', 'artifact_id': '42', 'run_id': 100,
                   'artifact_digest': 'sha256:'+'b'*64, 'package_digest': 'c'*64,
                   'body_hex': 'ab', 'site': 'https://example.test/', 'signed_entry_hex': 'beef'}
        state = {'mode': {'kind': 'unattended'}, 'pending': pending, 'head': None,
                 'site': 'https://example.test/', 'revision': 1}
        cfg = {'controller_repo': 'o/controller'}
        class API:
            def content(self, repo, path, tip, missing_ok=False): return None
            def api(self, method, path):
                return {'workflow_run': {'id': 100}, 'expired': False, 'digest': 'sha256:'+'b'*64}
        from types import SimpleNamespace
        args = SimpleNamespace(request_id=request, resume=True, source_repo='o/source',
            source_commit='a'*40, mod_path='provider', version='1.0.0', artifact_id=None,
            artifact_digest=None, artifact_name=None)
        with tempfile.TemporaryDirectory() as folder:
            old = os.getcwd(); os.chdir(folder)
            try:
                def download(api, repo, artifact_id, output): output.write_bytes(b'zip')
                with patch.dict(os.environ, {'GITHUB_RUN_ID':'200', 'GITHUB_RUN_ATTEMPT':'1'}), \
                    patch.object(controller, 'verify_tools'), patch.object(controller, 'protected_admission'), \
                    patch.object(controller, 'load_state', return_value=('tip', state)), \
                    patch.object(controller, 'download_artifact', side_effect=download), \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'history_at', return_value=[]), \
                    patch.object(controller, 'source_pins', return_value=[]), \
                    patch.object(controller, 'inspect_package', return_value={'package_digest':'c'*64,'body_hex':'ab'}):
                    controller.process_reserve(cfg, API(), args)
                    handoff = json.loads((pathlib.Path('.release-work')/request/'handoff.json').read_text())
                    self.assertEqual(handoff['mode'], 'signed')
                    self.assertEqual(handoff['artifact_digest'], pending['artifact_digest'])
                    self.assertEqual((pathlib.Path('.release-work')/request/'entry.bin').read_bytes(), bytes.fromhex('beef'))
            finally: os.chdir(old)

    def test_control_pause_requires_participant_and_advances_once(self):
        cfg = {'controller_repo':'o/controller', 'state_ref':'refs/heads/state',
               'control_ref':'refs/heads/control', 'participant_actor_id':42, 'control_binary':'control'}
        state = {'participant_actor_id':42, 'revision':3, 'pending':None}
        request = {'kind':'pause', 'expected_revision':3}
        class API:
            commits = 0
            def ref_tip(self, repo, ref): return 'state-tip'
            def content(self, repo, path, tip, missing_ok=False):
                return controller.canonical(request if path == 'request.json' else state)
            def commit_files(self, repo, ref, tip, files, message):
                self.commits += 1
                assert json.loads(files['state.json'])['revision'] == 4
        api = API()
        def transition(command, env, check):
            pathlib.Path(command[-1]).write_bytes(controller.canonical({**state, 'revision':4}))
        with patch.object(controller, 'verify_tools'), patch.object(controller, 'control_context', return_value=('control-tip',42,42)), \
             patch.object(controller.subprocess, 'run', side_effect=transition):
            controller.process_control(cfg, api, {})
            self.assertEqual(api.commits, 1)
        cfg['participant_actor_id'] = 43
        with patch.object(controller, 'verify_tools'), patch.object(controller, 'control_context', return_value=('control-tip',42,42)):
            with self.assertRaisesRegex(ValueError, 'enrolled participant'):
                controller.process_control(cfg, api, {})
        cfg['participant_actor_id'] = 42
        request['expected_revision'] = 2
        with patch.object(controller, 'verify_tools'), patch.object(controller, 'control_context', return_value=('control-tip',42,42)):
            with self.assertRaisesRegex(ValueError, 'stale state revision'):
                controller.process_control(cfg, api, {})
        request['expected_revision'] = 3
        state['pending'] = {'request_id': 'r-existing'}
        with patch.object(controller, 'verify_tools'), patch.object(controller, 'control_context', return_value=('control-tip',42,42)):
            with self.assertRaisesRegex(ValueError, 'cannot supersede pending release'):
                controller.process_control(cfg, api, {})

class CommitProof(unittest.TestCase):
    def test_signed_pending_commits_without_second_signature(self):
        request = 'r-' + 'a'*24
        pending = {'request_id':request, 'seq':1, 'body_hex':'ab', 'prev':'prior',
                   'time':100, 'signed_entry_hex':'beef', 'artifact_digest':'sha256:'+'d'*64,
                   'package_digest':'c'*64}
        state = {'controller_repo':'o/controller', 'channel':'participant',
                 'head':{'seq':0,'id':'prior'}, 'pending':pending, 'revision':2}
        entry = {'kind':'release','seq':1,'body_hex':'ab','prev':'prior','time':100,
                 'author':'participant','id':'entry-id'}
        cfg = {'controller_repo':'o/controller', 'inspect_binary':'inspect'}
        with tempfile.TemporaryDirectory() as folder:
            import os
            old = os.getcwd(); os.chdir(folder)
            try:
                root = pathlib.Path('.release-work')/request
                root.mkdir(parents=True)
                (root/'handoff.json').write_bytes(controller.canonical({'mode':'signed','tip':'tip',
                    'source_repo':'o/source','source_commit':'a'*40,'mod_path':'provider','version':'1.0.0'}))
                (root/'report.json').write_bytes(controller.canonical({'package_digest':'c'*64,
                    'reference':'key/provider@1.0.0','link':'link','source':True}))
                (root/'entry.bin').write_bytes(bytes.fromhex('beef'))
                (root/'package.watane').write_bytes(b'package')
                (root/'artifact.zip').write_bytes(b'zip')
                written = []
                from types import SimpleNamespace
                with patch.object(controller, 'load_state', return_value=('changed-tip', state)), \
                    patch.object(controller.subprocess, 'check_output', return_value=controller.canonical(entry)), \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'write_state', side_effect=lambda *a: written.append(a)):
                    with self.assertRaisesRegex(ValueError, 'tip changed after reservation'):
                        controller.process_commit(cfg, None, SimpleNamespace(request_id=request))
                    self.assertEqual(written, [])
                attacker_entry = {**entry, 'author':'attacker'}
                with patch.object(controller, 'load_state', return_value=('tip', state)), \
                    patch.object(controller.subprocess, 'check_output', return_value=controller.canonical(attacker_entry)), \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'write_state', side_effect=lambda *a: written.append(a)):
                    with self.assertRaisesRegex(ValueError, 'signed entry differs'):
                        controller.process_commit(cfg, None, SimpleNamespace(request_id=request))
                    self.assertEqual(written, [])
                with patch.object(controller, 'load_state', return_value=('tip', state)), \
                    patch.object(controller.subprocess, 'check_output', return_value=controller.canonical(entry)), \
                    patch.object(controller, 'artifact_package', return_value=b'package'), \
                    patch.object(controller, 'write_state', side_effect=lambda *a: written.append(a)):
                    controller.process_commit(cfg, None, SimpleNamespace(request_id=request))
                    self.assertEqual(len(written), 1)
                    files = written[0][-1]
                    self.assertEqual(files['entries/1'], bytes.fromhex('beef'))
                    self.assertEqual(files['packages/'+'c'*64], b'package')
            finally: os.chdir(old)


if __name__ == '__main__':
    unittest.main()
