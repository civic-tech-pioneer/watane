#!/usr/bin/env python3
"""Prepare the consumer's reviewed pin bump after the provider proof is public."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

ROOT = Path(__file__).resolve().parent


def pin(result):
    if result['mod_path'] != 'provider' or result['source_repo'] != 'civic-tech-pioneer/watane-release-proof-controller':
        raise ValueError('result is not the proof provider')
    reference = result['reference']
    publisher, tail = reference.split('/', 1)
    slug, version = tail.split('@', 1)
    if slug != 'provider' or version != '0.1.0':
        raise ValueError('unexpected provider release')
    base, selected = result['link'].rsplit('#', 1)
    if selected != 'provider' or not base.startswith(f'watane:{publisher}@https://'):
        raise ValueError('provider link differs')
    host_wit = ROOT/'provider/wit/deps/watane-host/host.wit'
    archive_root = json.loads((ROOT/'config.json').read_text())['tool_archive']['root']
    tool = re.fullmatch(r'watane-(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?)-x86_64-unknown-linux-gnu', archive_root)
    if tool is None:
        raise ValueError('pinned Watane release archive root has no version')
    tool_version = tool.group(1)
    lock = {'format': 1, 'watane': {'version': tool_version,
             'host_wit_sha256': hashlib.sha256(host_wit.read_bytes()).hexdigest()},
            'direct': [reference], 'providers': [{'release': reference, 'base': base,
            'entry': result['entry'], 'package': result['package_digest']}]}
    consumer = ROOT/'consumer'
    world = consumer/'wit/world.wit'
    text = world.read_text()
    line = '  import mods:provider/api@0.1.0;\n'
    if line not in text:
        if 'world consumer {\n' not in text:
            raise ValueError('consumer WIT world changed')
        text = text.replace('world consumer {\n', 'world consumer {\n' + line)
        world.write_text(text)
    (consumer/'deps.json').write_text(json.dumps({'mods:provider': publisher}, indent=2) + '\n')
    (consumer/'watane.lock').write_text(json.dumps(lock, indent=2) + '\n')
    generated = consumer/'wit/deps'
    if generated.is_symlink():
        raise ValueError('generated WIT path is a symlink')
    if generated.exists():
        shutil.rmtree(generated)
    print('Review consumer/wit/world.wit, consumer/deps.json and consumer/watane.lock; commit on protected main, await checks, then release consumer.')


if __name__ == '__main__':
    if len(sys.argv) != 2:
        raise SystemExit('usage: pin_consumer.py release-result.json')
    pin(json.loads(Path(sys.argv[1]).read_bytes()))
