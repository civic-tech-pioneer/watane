#!/usr/bin/env python3
"""Participant-side conversion of an app handoff export into control-ref data.

Run only on the participant's own machine. Reads exported public channel files and
handoff proof; it never opens or copies the identity key.
"""
import argparse
import base64
import json
from pathlib import Path
import re


def entries(folder, after=-1):
    root = Path(folder) / 'entries'
    values = []
    if root.exists():
        for path in sorted((p for p in root.iterdir() if p.name.isdecimal()), key=lambda p: int(p.name)):
            seq = int(path.name)
            if seq > after:
                values.append(path.read_bytes().hex())
    return values


def packages(folder):
    root = Path(folder) / 'packages'
    if not root.exists():
        return {}
    return {path.name: base64.b64encode(path.read_bytes()).decode() for path in root.iterdir()
            if path.is_file() and re.fullmatch(r'[0-9a-f]{64}', path.name)}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('kind', choices=['enroll', 'pause', 'take', 'return'])
    parser.add_argument('--revision', type=int)
    parser.add_argument('--app-answer', type=Path)
    parser.add_argument('--channel')
    parser.add_argument('--site')
    parser.add_argument('--actor-id', type=int)
    parser.add_argument('--holder')
    parser.add_argument('--generation', type=int)
    parser.add_argument('--after-seq', type=int, default=-1)
    parser.add_argument('--output', type=Path, default=Path('request.json'))
    args = parser.parse_args()
    if args.kind != 'enroll' and args.revision is None:
        parser.error(f'{args.kind} requires --revision')
    request = {'kind': args.kind, 'expected_revision': args.revision}
    if args.kind in ('enroll', 'return'):
        if args.app_answer is None:
            raise ValueError('app handoff answer is required')
        answer = json.loads(args.app_answer.read_bytes())
        request['proof'] = answer['proof']
        if args.kind == 'enroll':
            if not args.channel or not args.site or not args.actor_id:
                raise ValueError('enroll requires channel, site and participant actor id')
            request.update(channel=args.channel, site=args.site, participant_actor_id=args.actor_id,
                           export=entries(answer['export']), packages=packages(answer['export']))
        else:
            request['continuation'] = entries(answer['export'], args.after_seq)
            request['packages'] = packages(answer['export'])
    elif args.kind == 'take':
        if not args.holder or args.generation is None:
            raise ValueError('take requires holder and generation')
        request.update(holder=args.holder, generation=args.generation)
    with args.output.open('x') as output:
        output.write(json.dumps(request, separators=(',', ':')))
    print(args.output)


if __name__ == '__main__':
    main()
