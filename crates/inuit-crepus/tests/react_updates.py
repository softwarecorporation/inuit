"""A program that keeps focus and state between JSX snapshots."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

examples = Path(__file__).resolve().parents[3] / 'examples'
state = {'rows': [{'id': key, 'name': 'Sam'} for key in 'ab'], 'shown': False, 'onPick': 'pick'}


def draw(steps=()):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / 'data').write_text(json.dumps(state))
        (root / 'steps').write_text(json.dumps(steps))
        result = subprocess.run([
            sys.argv[1], 'render', examples / 'react/rows.jsx', '--context', root / 'data',
            '--font', examples / 'fonts/Geist-Regular.ttf', '--width', '320', '--height', '200',
            '--script', root / 'steps', '--tree', root / 'tree', '--snap', root / 'picture',
        ], check=True, capture_output=True, text=True)
        controls = json.loads((root / 'tree').read_text())['accessibility']
        buttons = [c for c in controls if c['role'] == 'button']
        assert [c['key'] for c in buttons] == [row['id'] for row in state['rows']]
        assert [c['name'] for c in buttons] == ['Sam', 'Sam']
        assert sum(c['name'] == 'Picked' for c in controls) == int(state['shown'])
        return ([c['key'] for c in buttons if c['focused']],
                [json.loads(line) for line in result.stdout.splitlines()],
                (root / 'picture').read_bytes())


_, lines, initial = draw([{'press': 'tab'}, {'press': 'enter'}])
focus, event = lines
assert focus == {'type': 'focus', 'focus': '#a'}
assert event == {'type': 'event', 'event': 'pick', 'key': 'a', 'path': 'screen/list/a'}
state['inuit'] = {'focusPath': event['path'], 'focus': {event['path']: {}}}
state['rows'].reverse()
if event['event'] == 'pick':
    state['shown'] = True
focused, lines, shown = draw()
assert focused == ['a'] and not lines
state['shown'] = False
focused, lines, hidden = draw()
assert focused == ['a'] and not lines and hidden != shown
state['rows'][1]['id'] = 'c'
focused, lines, replaced = draw()
assert not focused and not lines and replaced == initial
