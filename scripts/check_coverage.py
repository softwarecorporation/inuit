"""Check coverage.md offline, optionally against the two upstream checkouts."""

import argparse
import re
import subprocess
from collections import Counter
from pathlib import Path


DOCUMENT = Path(__file__).resolve().parents[1] / 'docs/design/coverage.md'
PINS = {
    'GPUI': 'zed-industries/gpui/blob/a923622dad256b17ee2b95f64d7d847f510754cd',
    'Rune': 'anomalyco/rune/blob/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac',
}


def check(source, roots):
    totals = {}
    marks = {}
    rows = {}
    priorities = []
    errors = []
    for number, line in enumerate(source.splitlines(), 1):
        if re.match(r'\| P\d+ ', line):
            priorities.extend(re.findall(r'`([A-Z]\d+)`', line))
        if not line.startswith('| '):
            continue
        cells = line.strip('|').strip().split(' | ')
        if len(cells) == 5 and all(s.isdigit() for s in cells[1:]):
            name = cells[0].split(']')[0].lstrip('[')
            totals[name] = list(map(int, cells[1:]))
        if cells[0] == 'Capability':
            columns = cells[1:]
            continue
        match = re.match(r'<a id="([A-Z]\d+)"></a>\1 · |\[([A-Z]\d+)\]\(#\2\) · ', cells[0])
        if not match:
            continue
        key = match[1] or match[2]
        row = cells[0][match.end():], cells[1]
        if match[1] and key not in rows:
            rows[key] = row
        elif match[1] or rows.get(key) != row:
            errors.append(f'{number}: duplicate or inconsistent {key}')
        for name, cell in zip(columns, cells[1:], strict=True):
            if name not in totals:
                errors.append(f'{number}: unknown column {name}')
            if cell == '?':
                continue
            evidence = re.fullmatch(r'\[([SPM])\]\((.+)\)', cell)
            if not evidence:
                errors.append(f'{number}: invalid {name} cell {cell}')
                continue
            mark, link = evidence.groups()
            marks[key, name] = mark
            path, _, anchor = link.partition('#')
            if path.startswith('https://'):
                if name not in PINS:
                    continue
                prefix = 'https://github.com/' + PINS[name] + '/'
                if not path.startswith(prefix):
                    errors.append(f'{number}: wrong {name} revision')
                    continue
                if not roots.get(name):
                    continue
                target = roots[name] / path.removeprefix(prefix)
            else:
                target = DOCUMENT.parent / path.split('?')[0]
            if not target.is_file():
                errors.append(f'{number}: missing {target}')
            elif anchor.startswith('L'):
                bounds = re.fullmatch(r'L(\d+)(?:-L(\d+))?', anchor)
                if not bounds or not 1 <= int(bounds[1]) <= int(bounds[2] or bounds[1]) <= len(target.read_bytes().splitlines()):
                    errors.append(f'{number}: invalid source range: {link}')

    if not rows or not {'Inuit', *PINS}.issubset(totals):
        errors.append('Missing matrix or comparison totals')
    for name, expected in totals.items():
        counts = Counter(marks.get((key, name), '?') for key in rows)
        actual = [counts[m] for m in 'SPM?']
        if actual != expected:
            errors.append(f'{name}: expected {expected}, found {actual}')
    gaps = [key for key in rows if marks.get((key, 'Inuit')) in ('P', 'M')]
    if Counter(gaps) != Counter(priorities):
        errors.append(f'Priority list must include each Inuit P/M once: {gaps}')
    if errors:
        raise SystemExit('\n'.join(dict.fromkeys(errors)))
    for name in PINS:
        missing = [k for k in gaps if marks.get((k, name)) == 'S' and marks[k, 'Inuit'] == 'M']
        print(name, 'S vs Inuit M:', *missing)
    print(f'{len(rows)} capabilities, {len(totals)} subjects, {len(gaps)} prioritized gaps')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for name in PINS:
        parser.add_argument('--' + name.lower(), type=Path, dest=name)
    roots = vars(parser.parse_args())
    for name, root in roots.items():
        if root and subprocess.check_output(['git', '-C', root, 'rev-parse', 'HEAD'], text=True).strip() != PINS[name].split('/')[-1]:
            parser.error(f'{name}: expected {PINS[name]}')
    check(DOCUMENT.read_text(), roots)
