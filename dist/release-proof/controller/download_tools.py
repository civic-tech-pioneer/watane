#!/usr/bin/env python3
"""Install only digest-pinned Watane release tools into a fresh proof job."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import tarfile
import tempfile
import urllib.request

TOOLS = {
    'dev': 'watane-dev',
    'fetch': 'watane-fetch',
    'inspect': 'watane-release-inspect',
    'sign': 'watane-release-sign',
    'control': 'watane-release-control',
}


def install(config, wanted):
    archive = config['tool_archive']
    digests = config['binary_sha256']
    if not wanted or any(name not in TOOLS for name in wanted):
        raise ValueError('unknown or empty tool selection')
    if any(len(digests[name]) != 64 or any(c not in '0123456789abcdef' for c in digests[name]) for name in wanted):
        raise ValueError('every selected tool needs a pinned SHA-256 from the release')
    if len(archive['sha256']) != 64 or any(c not in '0123456789abcdef' for c in archive['sha256']):
        raise ValueError('release archive needs a pinned SHA-256')
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / 'release.tar.gz'
        with urllib.request.urlopen(archive['url'], timeout=60) as response, path.open('wb') as output:
            shutil.copyfileobj(response, output)
        if hashlib.sha256(path.read_bytes()).hexdigest() != archive['sha256']:
            raise ValueError('release archive SHA-256 differs')
        with tarfile.open(path, 'r:gz') as tar:
            selected = {}
            for name in wanted:
                member = tar.getmember(f"{archive['root']}/bin/{TOOLS[name]}")
                if not member.isfile() or member.size > 100 * 1024 * 1024:
                    raise ValueError(f'{name} is not a bounded regular release file')
                data = tar.extractfile(member).read()
                if hashlib.sha256(data).hexdigest() != digests[name]:
                    raise ValueError(f'{name} binary SHA-256 differs')
                selected[name] = data
            vendor = {}
            if 'dev' in wanted:
                prefix = f"{archive['root']}/share/watane-dev/vendor/"
                for member in tar:
                    if not member.name.startswith(prefix) or member.isdir():
                        continue
                    relative = Path(member.name.removeprefix(prefix))
                    if not member.isfile() or not relative.parts or relative.is_absolute() or '..' in relative.parts or member.size > 20 * 1024 * 1024:
                        raise ValueError('unsafe vendor member')
                    vendor[relative] = tar.extractfile(member).read()
                if not vendor:
                    raise ValueError('release has no watane-dev vendor directory')
    target = Path('tools')
    target.mkdir(exist_ok=True)
    for name, data in selected.items():
        output = target / TOOLS[name]
        output.write_bytes(data)
        output.chmod(0o755)
    for relative, data in vendor.items():
        output = target / 'vendor' / relative
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_bytes(data)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('tools', nargs='+', choices=TOOLS)
    parser.add_argument('--config', default='config.json')
    args = parser.parse_args()
    install(json.loads(Path(args.config).read_bytes()), args.tools)
