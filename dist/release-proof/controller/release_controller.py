#!/usr/bin/env python3
"""Protected GitHub adapter for S429. Source code runs only in the prep job."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

API = 'https://api.github.com'
MAX_JSON = 1024 * 1024


def canonical(value):
    return json.dumps(value, separators=(',', ':'), ensure_ascii=False).encode()


def artifact_digest_hex(value):
    """Accept only GitHub's SHA-256 spelling or upload-artifact's bare hex."""
    match = re.fullmatch(r'(?:sha256:)?([0-9a-fA-F]{64})', value) if isinstance(value, str) else None
    return match.group(1).lower() if match else None


def valid_component(value):
    return bool(value) and value not in ('.', '..') and all(c.isascii() and (c.isalnum() or c in '-_.') for c in value)


def valid_repo(value):
    bits = value.split('/')
    return len(bits) == 2 and all(valid_component(x) for x in bits)


def source_policy(config, source_repo, mod_path):
    for item in config['sources']:
        if item['source_repo'] == source_repo and item['mod_path'] == mod_path:
            return item
    raise ValueError('source repository and mod path are not allowlisted')


def required_checks_pass(policy, check_runs, sha):
    checks = policy['required_checks']
    if not checks or any(not item['name'] or not isinstance(item['app_id'], int) or item['app_id'] < 1 for item in checks):
        raise ValueError('invalid required check-run policy')
    for wanted in checks:
        if not any(run.get('name') == wanted['name'] and run.get('app', {}).get('id') == wanted['app_id']
                   and run.get('head_sha') == sha and run.get('status') == 'completed'
                   and run.get('conclusion') == 'success' for run in check_runs):
            raise ValueError(f"required check run {wanted['name']} from app {wanted['app_id']} is missing")


def producing_run_matches(config, run, actor, sha):
    if (run.get('id') != int(os.environ['GITHUB_RUN_ID'])
            or run.get('run_attempt') != int(os.environ['GITHUB_RUN_ATTEMPT'])
            or run.get('event') != 'workflow_dispatch'
            or run.get('workflow_id') != config['workflow_id']
            or run.get('head_repository', {}).get('full_name') != config['controller_repo']
            or run.get('head_branch') != config['default_branch']
            or run.get('head_sha') != sha
            or run.get('actor', {}).get('id') != actor
            or run.get('triggering_actor', {}).get('id') != actor):
        raise ValueError('run, actor or protected workflow differs')


def verify_resume(existing, request_id, source_repo, source_commit, mod_path, version, package_digest):
    if existing['request_id'] != request_id or existing['source_repo'] != source_repo or existing['source_commit'] != source_commit \
            or existing['mod_path'] != mod_path or existing['version'] != version \
            or existing['package_digest'] != package_digest:
        raise ValueError('resume differs from immutable release intent or digest')


def pending_resume_mode(pending):
    return 'signed' if pending['signed_entry_hex'] is not None else 'sign'


def release_order(declarations):
    """Topological order for the two proof mods, independent of input order."""
    paths = {d['mod_path']: d for d in declarations}
    result, visiting, visited = [], set(), set()
    def visit(path):
        if path in visiting:
            raise ValueError('provider dependency cycle')
        if path in visited:
            return
        visiting.add(path)
        for provider in paths[path]['providers']:
            if provider not in paths:
                raise ValueError('missing proof provider')
            visit(provider)
        visiting.remove(path)
        visited.add(path)
        result.append(path)
    for path in paths:
        visit(path)
    return result


class GitHub:
    def __init__(self, token):
        if not token:
            raise ValueError('GitHub token missing')
        self.token = token

    def api(self, method, path, body=None, missing_ok=False, limit=MAX_JSON):
        data = None if body is None else canonical(body)
        request = urllib.request.Request(API + '/' + path.lstrip('/'), data=data, method=method,
            headers={'Accept': 'application/vnd.github+json', 'Authorization': 'Bearer ' + self.token,
                     'User-Agent': 'watane-release-proof', 'X-GitHub-Api-Version': '2022-11-28',
                     **({'Content-Type': 'application/json'} if data is not None else {})})
        try:
            with urllib.request.urlopen(request, timeout=30) as reply:
                raw = reply.read(limit + 1)
                if len(raw) > limit:
                    raise ValueError('GitHub API response too large')
                return json.loads(raw) if raw else None
        except urllib.error.HTTPError as error:
            if missing_ok and error.code == 404:
                return None
            raise ValueError(f'GitHub API {method} {path}: HTTP {error.code}') from None

    def content(self, repo, path, commit, missing_ok=False):
        encoded = urllib.parse.quote(path, safe='/')
        value = self.api('GET', f'repos/{repo}/contents/{encoded}?ref={commit}', missing_ok=missing_ok)
        if value is None:
            return None
        if value.get('encoding') == 'none':
            commit_info = self.api('GET', f'repos/{repo}/git/commits/{commit}')
            tree = self.api('GET', f'repos/{repo}/git/trees/{commit_info["tree"]["sha"]}?recursive=1')
            blob = next((item['sha'] for item in tree['tree'] if item['path'] == path and item['type'] == 'blob'), None)
            if blob is None:
                raise ValueError('protected blob missing')
            value = self.api('GET', f'repos/{repo}/git/blobs/{blob}', limit=100 * 1024 * 1024)
        if value.get('encoding') != 'base64':
            raise ValueError('GitHub content is not base64')
        return base64.b64decode(value['content'], validate=False)

    def ref_tip(self, repo, ref):
        value = self.api('GET', f'repos/{repo}/git/ref/{ref.removeprefix("refs/")}')
        if value['object']['type'] != 'commit':
            raise ValueError('state ref is not a commit')
        return value['object']['sha']

    def commit_files(self, repo, ref, expected_tip, files, message):
        commit = self.api('GET', f'repos/{repo}/git/commits/{expected_tip}')
        tree = []
        for path, content in files.items():
            blob = self.api('POST', f'repos/{repo}/git/blobs', {'content': base64.b64encode(content).decode(), 'encoding': 'base64'})
            tree.append({'path': path, 'mode': '100644', 'type': 'blob', 'sha': blob['sha']})
        next_tree = self.api('POST', f'repos/{repo}/git/trees', {'base_tree': commit['tree']['sha'], 'tree': tree})
        child = self.api('POST', f'repos/{repo}/git/commits',
                         {'message': message, 'tree': next_tree['sha'], 'parents': [expected_tip]})
        if self.ref_tip(repo, ref) != expected_tip:
            raise ValueError('protected ref moved before compare and swap')
        self.api('PATCH', f'repos/{repo}/git/refs/{ref.removeprefix("refs/")}', {'sha': child['sha'], 'force': False})
        return child['sha']


def load_state(api, config, require_unattended=True):
    repo, ref = config['controller_repo'], config['state_ref']
    tip = api.ref_tip(repo, ref)
    raw = api.content(repo, 'state.json', tip)
    state = json.loads(raw)
    if canonical(state) != raw or state['controller_repo'] != repo or state['state_ref'] != ref or state['site'] != config['site_base']:
        raise ValueError('protected state is noncanonical or configured differently')
    if require_unattended and state['mode']['kind'] != 'unattended':
        raise ValueError('writer is not unattended')
    return tip, state


def resolve_intent(api, config, args):
    if not args.resume:
        if not all((args.source_repo, args.source_commit, args.mod_path, args.version)):
            raise ValueError('new release intent is incomplete')
        return
    tip, state = load_state(api, config, require_unattended=False)
    pending = state['pending']
    if pending is not None and pending['request_id'] == args.request_id:
        source = pending
        world_path = 'wit/world.wit' if source['mod_path'] == '.' else source['mod_path'] + '/wit/world.wit'
        world = api.content(source['source_repo'], world_path, source['source_commit']).decode()
        match = re.search(r'^\s*package\s+mods:[a-z0-9-]+@([^;\s]+);', world, re.MULTILINE)
        if match is None:
            raise ValueError('reserved source WIT has no version')
        version = match.group(1)
    else:
        raw = api.content(config['controller_repo'], f'requests/{args.request_id}.json', tip, missing_ok=True)
        if raw is None:
            raise ValueError('resume request is not reserved or committed')
        source = json.loads(raw)
        version = source['version']
    for field, value in [('source_repo', source['source_repo']), ('source_commit', source['source_commit']),
                         ('mod_path', source['mod_path']), ('version', version)]:
        given = getattr(args, field)
        if given is not None and given != value:
            raise ValueError('resume differs from immutable release intent')
        setattr(args, field, value)


def history_at(api, config, tip, state):
    head = state['head']
    count = 0 if head is None else head['seq'] + 1
    if count > 10000:
        raise ValueError('proof history exceeds bound')
    values = []
    for seq in range(count):
        raw = api.content(config['controller_repo'], f'entries/{seq}', tip)
        values.append(raw.hex())
    return values


def inspect_package(config, package, state, history, pins):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        for name, value in [('state.json', state), ('history.json', history), ('providers.json', pins)]:
            (root / name).write_bytes(canonical(value))
        return json.loads(subprocess.check_output([config['inspect_binary'], str(package), str(root/'state.json'),
                        str(root/'history.json'), str(root/'providers.json')], text=True))


def artifact_package(archive, digest):
    if archive.stat().st_size > 80 * 1024 * 1024 or hashlib.sha256(archive.read_bytes()).hexdigest() != artifact_digest_hex(digest):
        raise ValueError('artifact ZIP digest differs')
    with zipfile.ZipFile(archive) as zip_file:
        members = zip_file.infolist()
        if len(members) != 1 or members[0].filename != 'package.watane' or members[0].is_dir() or members[0].file_size > 67_108_864:
            raise ValueError('artifact must hold one bounded package.watane')
        with zip_file.open(members[0]) as member:
            data = member.read(67_108_865)
        if len(data) > 67_108_864:
            raise ValueError('artifact package exceeds bound')
        return data


def download_artifact(api, repo, artifact_id, output):
    class NoRedirect(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, request, response, code, message, headers, new_url):
            return None
    opener = urllib.request.build_opener(NoRedirect)
    request = urllib.request.Request(f'{API}/repos/{repo}/actions/artifacts/{artifact_id}/zip',
        headers={'Authorization': 'Bearer ' + api.token, 'Accept': 'application/vnd.github+json',
                 'User-Agent': 'watane-release-proof'})
    try:
        opener.open(request, timeout=30)
        raise ValueError('artifact download did not redirect')
    except urllib.error.HTTPError as error:
        if error.code not in (302, 307):
            raise ValueError(f'artifact download HTTP {error.code}') from None
        location = error.headers.get('Location', '')
    parsed = urllib.parse.urlparse(location)
    if parsed.scheme != 'https' or not parsed.hostname or not (parsed.hostname.endswith('.githubusercontent.com') or parsed.hostname == 'githubusercontent.com' or parsed.hostname.endswith('.blob.core.windows.net')):
        raise ValueError('artifact redirect host differs from GitHub storage')
    with urllib.request.urlopen(urllib.request.Request(location, headers={'User-Agent':'watane-release-proof'}), timeout=60) as reply:
        with output.open('xb') as file:
            total = 0
            while chunk := reply.read(1024 * 1024):
                total += len(chunk)
                if total > 80 * 1024 * 1024:
                    raise ValueError('artifact ZIP exceeds bound')
                file.write(chunk)


def protected_admission(api, config, source_repo, source_commit, mod_path, version):
    signer_allowlist = json.loads(Path('.github/watane-release-allowlist.json').read_bytes())
    signer_policy = [{key: value for key, value in item.items() if key in
                      ('source_repo', 'mod_path', 'protected_branch', 'required_checks', 'dispatch_actor_ids')}
                     for item in config['sources']]
    if not allowlist_matches(signer_allowlist, signer_policy):
        raise ValueError('signer allowlist differs from protected controller configuration')
    if not valid_repo(source_repo) or not (mod_path == '.' or all(valid_component(part) for part in mod_path.split('/'))) \
            or len(source_commit) != 40 or any(c not in '0123456789abcdef' for c in source_commit):
        raise ValueError('invalid exact source identity')
    policy = source_policy(config, source_repo, mod_path)
    repo = config['controller_repo']
    run = api.api('GET', f'repos/{repo}/actions/runs/{os.environ["GITHUB_RUN_ID"]}/attempts/{os.environ["GITHUB_RUN_ATTEMPT"]}')
    branch = api.api('GET', f'repos/{repo}/branches/{config["default_branch"]}')
    if not branch['protected'] or branch['commit']['sha'] != os.environ['GITHUB_SHA']:
        raise ValueError('workflow SHA is not the protected default branch tip')
    actor = policy['dispatch_actor_ids']
    if not actor or run.get('actor', {}).get('id') not in actor or run.get('triggering_actor', {}).get('id') not in actor:
        raise ValueError('dispatch actor not authorized')
    producing_run_matches(config, run, run['actor']['id'], os.environ['GITHUB_SHA'])
    source_branch = api.api('GET', f'repos/{source_repo}/branches/{urllib.parse.quote(policy["protected_branch"], safe="")}')
    if not source_branch['protected']:
        raise ValueError('source branch is not protected')
    protected_tip = source_branch['commit']['sha']
    comparison = api.api('GET', f'repos/{source_repo}/compare/{source_commit}...{protected_tip}')
    if comparison['status'] not in ('identical', 'ahead'):
        raise ValueError('source commit is not on protected release branch')
    checks = api.api('GET', f'repos/{source_repo}/commits/{source_commit}/check-runs?per_page=100&filter=latest')
    if checks['total_count'] > 100:
        raise ValueError('check-run result exceeds bounded page')
    required_checks_pass(policy, checks['check_runs'], source_commit)
    world_path = 'wit/world.wit' if mod_path == '.' else mod_path + '/wit/world.wit'
    world = api.content(source_repo, world_path, source_commit).decode()
    match = re.search(r'^\s*package\s+mods:[a-z0-9-]+@([^;\s]+);', world, re.MULTILINE)
    if match is None or match.group(1) != version:
        raise ValueError('version differs from exact source WIT')
    return policy


def allowlist_matches(protected, configured):
    return protected == configured


def signed_entry_matches(entry, pending, state):
    return entry['kind'] == 'release' and entry['seq'] == pending['seq'] \
        and entry['body_hex'] == pending['body_hex'] and entry['author'] == state['channel'] \
        and entry['prev'] == pending['prev'] and entry['time'] == pending['time']


def site_predecessor_matches(site_head, entry, prior, seq):
    return (site_head is None and seq == 0) or (site_head is not None and site_head in (entry, prior))


def control_actor_matches(participant, actor, trigger, state, request):
    return actor == participant and trigger == participant and (state is None
        and request.get('participant_actor_id') == participant or state is not None
        and state['participant_actor_id'] == participant)


def source_pins(api, source_repo, source_commit, mod_path):
    lock_path = 'watane.lock' if mod_path == '.' else mod_path + '/watane.lock'
    raw = api.content(source_repo, lock_path, source_commit, missing_ok=True)
    if raw is None:
        return []
    lock = json.loads(raw)
    if lock['format'] != 1:
        raise ValueError('unsupported source lock format')
    records = {record['release']: record for record in lock['providers']}
    pins = []
    for reference in lock['direct']:
        record = records.get(reference)
        if record is None:
            raise ValueError('direct provider missing from source lock')
        _key, tail = reference.split('/', 1)
        slug, _version = tail.split('@', 1)
        base = record['base']
        link = f'{base}#{slug}'
        pins.append({'reference': reference, 'link': link, 'entry': record['entry'], 'package': record['package']})
    return pins


def verify_tools(config):
    for key, digest in config['binary_sha256'].items():
        if key == 'dev':
            continue  # Keyless prep checks this at download; no maker tool enters a credentialed job.
        path = Path(config[key + '_binary'])
        if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f'{key} binary differs from independently pinned digest')


def write_state(api, config, tip, old, updated, files):
    if api.ref_tip(config['controller_repo'], config['state_ref']) != tip or updated['revision'] != old['revision'] + 1:
        raise ValueError('protected tip or revision changed')
    return api.commit_files(config['controller_repo'], config['state_ref'], tip,
                            {'state.json': canonical(updated), **files}, 'S429 release state revision ' + str(updated['revision']))



def handoff_root(request_id):
    if not re.fullmatch(r'r-[0-9a-f]{24}', request_id):
        raise ValueError('invalid release request id')
    root = Path('.release-work') / request_id
    root.mkdir(parents=True, exist_ok=True)
    return root


def handoff_write(root, values):
    (root/'handoff.json').write_bytes(canonical(values))
    output = os.environ.get('GITHUB_OUTPUT')
    if output:
        with open(output, 'a', encoding='utf8') as file:
            for key in ('mode', 'tip'):
                print(f'{key}={values.get(key, "")}', file=file)


def process_reserve(config, api, args):
    verify_tools(config)
    protected_admission(api, config, args.source_repo, args.source_commit, args.mod_path, args.version)
    tip, state = load_state(api, config, require_unattended=False)
    root = handoff_root(args.request_id)
    record_raw = api.content(config['controller_repo'], f'requests/{args.request_id}.json', tip, missing_ok=True)
    if record_raw is not None:
        record = json.loads(record_raw)
        if not args.resume:
            raise ValueError('request id already committed; use --resume')
        verify_resume(record, args.request_id, args.source_repo, args.source_commit, args.mod_path,
                      args.version, record['package_digest'])
        handoff_write(root, {'mode': 'committed', 'tip': tip})
        return
    if state['mode']['kind'] != 'unattended':
        raise ValueError('writer is not unattended')
    pending = state['pending']
    if pending is not None:
        if not args.resume or any(pending[key] != value for key, value in [
                ('request_id', args.request_id), ('source_repo', args.source_repo),
                ('source_commit', args.source_commit), ('mod_path', args.mod_path)]):
            raise ValueError('unresolved reservation belongs to another request')
        artifact_id, artifact_digest, artifact_run_id = int(pending['artifact_id']), pending['artifact_digest'], pending['run_id']
    else:
        if args.resume or not args.artifact_id or not args.artifact_digest or not args.artifact_name:
            raise ValueError('new request needs one immutable artifact')
        artifact_id, artifact_digest, artifact_run_id = args.artifact_id, args.artifact_digest, int(os.environ['GITHUB_RUN_ID'])
    artifact = api.api('GET', f'repos/{config["controller_repo"]}/actions/artifacts/{artifact_id}')
    digest_hex = artifact_digest_hex(artifact_digest)
    if artifact['workflow_run']['id'] != artifact_run_id or artifact['expired'] or digest_hex is None \
            or artifact_digest_hex(artifact['digest']) != digest_hex \
            or (pending is None and artifact['name'] != args.artifact_name):
        raise ValueError('artifact provenance or digest differs')
    if pending is None:
        artifact_digest = 'sha256:' + digest_hex
    archive = root/'artifact.zip'
    download_artifact(api, config['controller_repo'], artifact_id, archive)
    package_bytes = artifact_package(archive, artifact_digest)
    package = root/'package.watane'
    package.write_bytes(package_bytes)
    history = history_at(api, config, tip, state)
    pins = source_pins(api, args.source_repo, args.source_commit, args.mod_path)
    report = inspect_package(config, package, state, history, pins)
    if pending is None:
        pending = {'request_id': args.request_id, 'source_repo': args.source_repo,
                   'source_commit': args.source_commit, 'mod_path': args.mod_path,
                   'artifact_id': str(artifact_id), 'run_id': int(os.environ['GITHUB_RUN_ID']),
                   'run_attempt': int(os.environ['GITHUB_RUN_ATTEMPT']), 'artifact_digest': artifact_digest,
                   'package_digest': report['package_digest'], 'body_hex': report['body_hex'],
                   'seq': 0 if state['head'] is None else state['head']['seq'] + 1,
                   'prev': None if state['head'] is None else state['head']['id'],
                   'time': int(time.time() * 1000), 'site': state['site'], 'signed_entry_hex': None}
        updated = dict(state)
        updated['pending'] = pending
        updated['revision'] += 1
        tip = write_state(api, config, tip, state, updated, {})
        state = updated
        print('reservation', args.request_id, flush=True)
    elif any(pending[key] != value for key, value in [('package_digest', report['package_digest']),
            ('artifact_digest', artifact_digest), ('body_hex', report['body_hex']), ('site', state['site'])]):
        raise ValueError('pending reservation differs from package or site')
    (root/'history.json').write_bytes(canonical(history))
    (root/'providers.json').write_bytes(canonical(pins))
    (root/'report.json').write_bytes(canonical(report))
    (root/'state.json').write_bytes(canonical(state))
    mode = pending_resume_mode(pending)
    if mode == 'signed':
        (root/'entry.bin').write_bytes(bytes.fromhex(pending['signed_entry_hex']))
    handoff_write(root, {'mode': mode, 'tip': tip, 'source_repo': args.source_repo,
                         'source_commit': args.source_commit, 'mod_path': args.mod_path,
                         'version': args.version, 'artifact_digest': artifact_digest})


def process_commit(config, api, args):
    root = handoff_root(args.request_id)
    handoff = json.loads((root/'handoff.json').read_bytes())
    if handoff['mode'] == 'committed':
        return
    tip, state = load_state(api, config)
    if tip != handoff['tip']:
        raise ValueError('protected tip changed after reservation or signing')
    pending = state['pending']
    if pending is None or pending['request_id'] != args.request_id:
        raise ValueError('pending reservation missing or changed')
    report = json.loads((root/'report.json').read_bytes())
    entry_path = root/'entry.bin'
    entry_bytes = entry_path.read_bytes()
    entry = json.loads(subprocess.check_output([config['inspect_binary'], '--entry', str(entry_path)], text=True))
    if not signed_entry_matches(entry, pending, state):
        raise ValueError('signed entry differs from protected reservation')
    if pending['signed_entry_hex'] is None:
        updated = dict(state)
        updated['pending'] = dict(pending)
        updated['pending']['signed_entry_hex'] = entry_bytes.hex()
        updated['revision'] += 1
        tip = write_state(api, config, tip, state, updated, {})
        state = updated
        pending = updated['pending']
        print('signature recorded', args.request_id, flush=True)
    elif pending['signed_entry_hex'] != entry_bytes.hex():
        raise ValueError('signed entry differs from durable signature')
    package_bytes = (root/'package.watane').read_bytes()
    if artifact_package(root/'artifact.zip', pending['artifact_digest']) != package_bytes \
            or report['package_digest'] != pending['package_digest']:
        raise ValueError('staged package changed after signing')
    updated = dict(state)
    updated['head'] = {'seq': entry['seq'], 'id': entry['id']}
    updated['pending'] = None
    updated['revision'] += 1
    record = {'request_id': args.request_id, 'source_repo': handoff['source_repo'],
              'source_commit': handoff['source_commit'], 'mod_path': handoff['mod_path'],
              'version': handoff['version'], 'package_digest': pending['package_digest'],
              'artifact_digest': pending['artifact_digest'], 'reference': report['reference'],
              'link': report['link'], 'entry': entry['id'], 'seq': entry['seq'], 'source': report['source']}
    write_state(api, config, tip, state, updated,
                {f'entries/{entry["seq"]}': entry_bytes, f'packages/{pending["package_digest"]}': package_bytes,
                 f'requests/{args.request_id}.json': canonical(record)})
    print(canonical(record).decode())

def process_deploy(config, read_api, site_api, request_id):
    verify_tools(config)
    tip, state = load_state(read_api, config, require_unattended=False)
    raw = read_api.content(config['controller_repo'], f'requests/{request_id}.json', tip)
    record = json.loads(raw)
    seq = record['seq']
    if state['head'] is None or state['head']['seq'] < seq:
        raise ValueError('request is not in the committed protected history')
    entry = read_api.content(config['controller_repo'], f'entries/{seq}', tip)
    package = read_api.content(config['controller_repo'], f'packages/{record["package_digest"]}', tip)
    site_repo, site_ref = config['site_repo'], config['site_ref']
    site_tip = site_api.ref_tip(site_repo, site_ref)
    # The site job writes only the signed export. It has no state or identity token.
    site_head = site_api.content(site_repo, 'head', site_tip, missing_ok=True)
    prior = None if seq == 0 else read_api.content(config['controller_repo'], f'entries/{seq-1}', tip)
    if not site_predecessor_matches(site_head, entry, prior, seq):
        raise ValueError('site head is not the protected predecessor or exact release')
    existing_entry = site_api.content(site_repo, f'entries/{seq}', site_tip, missing_ok=True)
    if existing_entry is not None and existing_entry != entry:
        raise ValueError('site has conflicting entry')
    existing_package = site_api.content(site_repo, f'packages/{record["package_digest"]}', site_tip, missing_ok=True)
    if existing_package is not None and existing_package != package:
        raise ValueError('site has conflicting package')
    if site_head != entry or existing_entry is None or existing_package is None:
        site_tip = site_api.commit_files(site_repo, site_ref, site_tip,
                              {f'entries/{seq}': entry, f'packages/{record["package_digest"]}': package,
                               'head': entry}, 'Publish ' + record['reference'])
    print('site push', request_id, flush=True)
    # A branch commit made with GITHUB_TOKEN does not start a Pages build.
    site_api.api('POST', f'repos/{site_repo}/pages/builds')
    wait_for_public(site_api, config, site_tip, record)
    print('public verification', request_id, flush=True)
    Path('release-result.json').write_bytes(canonical(record))
    print(canonical(record).decode())


def wait_for_public(site_api, config, site_tip, record, fetch=None, sleep=time.sleep, attempts=21):
    """Pages build plus CDN propagation; only transient behind/missing reads retry."""
    if fetch is None:
        def fetch(command):
            return subprocess.run(command, capture_output=True, text=True, check=False)
    repo = config['site_repo']
    for attempt in range(attempts):
        build = site_api.api('GET', f'repos/{repo}/pages/builds/latest', missing_ok=True) or {}
        if build.get('status') == 'built' and build.get('commit') == site_tip:
            with tempfile.TemporaryDirectory() as cache:
                result = fetch([config['fetch_binary'], '--cache', cache, '--reference', record['reference'],
                    '--link', record['link'], '--entry', record['entry'], '--package', record['package_digest'],
                    '--require-live'])
            if result.returncode == 0:
                return
            cause = (result.stderr or '').lower()
            transient = any(term in cause for term in (
                'unknown release', 'site does not serve the current head', 'not found',
                'request timed out', 'timed out', 'http 5xx from')) \
                or re.search(r'\bhttp 5[0-9][0-9]\b', cause) is not None
            if not transient:
                raise ValueError(f'public verification refused: {result.stderr}')
        elif build.get('status') in ('errored', 'failed') and build.get('commit') == site_tip:
            raise ValueError('Pages build failed for pushed commit')
        if attempt + 1 < attempts:
            sleep(30)
    raise ValueError('Pages build or public bytes did not reach the pushed commit within ten minutes')


def control_context(config, api, event):
    run = event['workflow_run']
    repo = config['controller_repo']
    branch = config['control_ref'].removeprefix('refs/heads/')
    if event['action'] != 'completed' or run['conclusion'] != 'success' or run['event'] != 'push' \
            or run['workflow_id'] != config['control_admit_workflow_id'] \
            or run['head_repository']['full_name'] != repo or run['head_branch'] != branch:
        raise ValueError('control event is not the protected admission workflow')
    tip = api.ref_tip(repo, config['control_ref'])
    if tip != run['head_sha']:
        raise ValueError('control ref moved after admission')
    protected = api.api('GET', f'repos/{repo}/branches/{urllib.parse.quote(branch, safe="")}')
    if not protected['protected']:
        raise ValueError('participant control ref is not protected')
    main = api.api('GET', f'repos/{repo}/branches/{config["default_branch"]}')
    if not main['protected'] or main['commit']['sha'] != os.environ['GITHUB_SHA']:
        raise ValueError('management code is not protected main tip')
    actor = run['actor']['id']
    trigger = run['triggering_actor']['id']
    if not isinstance(actor, int) or not isinstance(trigger, int) or actor < 1 or trigger < 1:
        raise ValueError('control actor ids are missing')
    return tip, actor, trigger


def process_control(config, api, event):
    verify_tools(config)
    control_tip, actor, trigger = control_context(config, api, event)
    raw = api.content(config['controller_repo'], 'request.json', control_tip)
    request = json.loads(raw)
    if request['kind'] not in ('enroll', 'pause', 'take', 'return'):
        raise ValueError('unsupported control request')
    state_tip = api.ref_tip(config['controller_repo'], config['state_ref'])
    state_raw = api.content(config['controller_repo'], 'state.json', state_tip, missing_ok=True)
    state = json.loads(state_raw) if state_raw is not None else None
    participant = config['participant_actor_id']
    if not control_actor_matches(participant, actor, trigger, state, request):
        raise ValueError('control request is not from enrolled participant')
    if request.get('expected_revision') != (None if state is None else state['revision']):
        raise ValueError('control request targets stale state revision')
    if state is not None and state['pending'] is not None:
        raise ValueError('control request cannot supersede pending release')
    # expected_revision is a workflow guard; the Rust transition accepts only its
    # own typed fields, so remove this one before it validates the request.
    typed = {key: value for key, value in request.items() if key not in ('expected_revision', 'packages')}
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        if state_raw is not None:
            (root/'state.json').write_bytes(state_raw)
        (root/'request.json').write_bytes(canonical(typed))
        environment = dict(os.environ)
        environment.update(WATANE_CONTROLLER_REPO=config['controller_repo'],
                           WATANE_INITIATING_ACTOR_ID=str(actor), WATANE_TRIGGERING_ACTOR_ID=str(trigger))
        subprocess.run([config['control_binary'], str(root/'state.json'), str(root/'request.json'),
                        config['state_ref'], config['control_ref'], str(root/'next.json')], env=environment, check=True)
        next_raw = (root/'next.json').read_bytes()
        next_state = json.loads(next_raw)
        if next_state['revision'] != (0 if state is None else state['revision'] + 1):
            raise ValueError('control transition did not advance exact revision')
        files = {}
        if request['kind'] in ('enroll', 'return'):
            for value in request.get('export', request.get('continuation', [])):
                entry_path = root/'entry.bin'
                entry_path.write_bytes(bytes.fromhex(value))
                entry = json.loads(subprocess.check_output([config['inspect_binary'], '--entry', str(entry_path)], text=True))
                files[f'entries/{entry["seq"]}'] = entry_path.read_bytes()
            for name, encoded in request.get('packages', {}).items():
                if not re.fullmatch(r'[0-9a-f]{64}', name):
                    raise ValueError('control package id is invalid')
                package_path = root/'package.watane'
                package_path.write_bytes(base64.b64decode(encoded, validate=True))
                actual = subprocess.check_output([config['inspect_binary'], '--package-id', str(package_path)], text=True).strip()
                if actual != name:
                    raise ValueError('control package digest differs')
                files[f'packages/{name}'] = package_path.read_bytes()
        api.commit_files(config['controller_repo'], config['state_ref'], state_tip,
                         {'state.json': next_raw, **files}, 'S429 participant control ' + request['kind'])
        print('control', request['kind'], next_state['revision'])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('mode', choices=['admit', 'reserve', 'commit', 'deploy', 'control'])
    parser.add_argument('--config', required=True)
    parser.add_argument('--request-id')
    parser.add_argument('--source-repo')
    parser.add_argument('--source-commit')
    parser.add_argument('--mod-path')
    parser.add_argument('--version')
    parser.add_argument('--resume', action='store_true')
    parser.add_argument('--archive')
    parser.add_argument('--artifact-id', type=int)
    parser.add_argument('--artifact-digest')
    parser.add_argument('--artifact-name')
    args = parser.parse_args()
    config = json.loads(Path(args.config).read_bytes())
    if config['controller_repo'] != os.environ['GITHUB_REPOSITORY'] or os.environ['GITHUB_REF'] != 'refs/heads/' + config['default_branch']:
        raise ValueError('controller repository or protected ref differs')
    if args.mode != 'control' and not args.request_id:
        raise ValueError('request id required')
    if args.mode in ('admit', 'reserve'):
        resolve_intent(GitHub(os.environ['GITHUB_TOKEN']), config, args)
    if args.mode == 'admit':
        protected_admission(GitHub(os.environ['GITHUB_TOKEN']), config, args.source_repo, args.source_commit, args.mod_path, args.version)
        print('admitted', args.request_id)
    elif args.mode == 'reserve':
        process_reserve(config, GitHub(os.environ['GITHUB_TOKEN']), args)
    elif args.mode == 'commit':
        process_commit(config, GitHub(os.environ['GITHUB_TOKEN']), args)
    elif args.mode == 'deploy':
        process_deploy(config, GitHub(os.environ['GITHUB_TOKEN']), GitHub(os.environ['GITHUB_TOKEN']), args.request_id)
    else:
        process_control(config, GitHub(os.environ['GITHUB_TOKEN']),
                        json.loads(Path(os.environ['GITHUB_EVENT_PATH']).read_bytes()))


if __name__ == '__main__':
    try:
        main()
    except (ValueError, KeyError, subprocess.CalledProcessError, OSError) as error:
        print(f'watane-release-controller: {error}', file=sys.stderr)
        sys.exit(1)
