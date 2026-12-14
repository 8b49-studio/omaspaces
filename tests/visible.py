"""Measure an installed, focused preview window on a named laptop output."""
import io
import json
import os
import socket
import subprocess as sp
import time
from urllib.parse import quote

from PIL import Image

output = os.environ['LAPTOP_OUTPUT']
assert output.startswith('eDP-')
pid = int(os.environ['PREVIEW_PID'])
monitor, = [m for m in json.loads(sp.check_output(['hyprctl', 'monitors', '-j'])) if m['name'] == output]
path = os.environ['XDG_RUNTIME_DIR'] + '/omaspaces-preview.sock'


def focused():
    win = json.loads(sp.check_output(['hyprctl', 'activewindow', '-j']))
    assert win['monitor'] == monitor['id'] and win['pid'] == pid
    assert win['class'] == 'omaspaces' and win['title'] == 'OmaSpaces · preview'
    return win['at']


def call(op, **kwargs):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(5)
        s.connect(path)
        s.sendall(json.dumps(dict(op=op, **kwargs)).encode() + b'\n')
        return json.loads(s.makefile().readline())


def shortcut(key, shift):
    focused()
    mods = ['-M', 'shift'] if shift else []
    release = ['-m', 'shift'] if shift else []
    sp.run(['wtype', '-M', 'ctrl', *mods, '-s', '10', '-k', key,
            '-s', '10', *release, '-m', 'ctrl', '-s', '5'], check=True)


def visible(color, start):
    x, y = focused()
    while time.monotonic() - start < 1:
        data = sp.check_output(['grim', '-g', f'{x+10},{y+200} 5x5', '-'])
        if Image.open(io.BytesIO(data)).convert('RGB').getpixel((1, 1)) == color:
            return round(1000 * (time.monotonic() - start))
    raise TimeoutError('No matching frame')


focused()
assert call('list')['result'] == []
tasks = []
colors = [(17, 47, 42), (37, 39, 68)]
try:
    for name, color in zip(['Jade', 'Indigo'], colors):
        task = call('create', name=name)['result']
        tasks.append(task)
        page = f'<title>{name}</title><body style="background:rgb{color};color:#ddd;display:grid;place-items:center;font:26px monospace">{name}'
        assert 'result' in call('goto', id=task, arg='data:text/html,' + quote(page))
        start = time.monotonic()
        assert call('handoff', id=task)['result']
        print(json.dumps(dict(handoff_ms=visible(color, start))))
        assert 'Human has control' in call('snapshot', id=task)['error']
    for i in range(32):
        start = time.monotonic()
        shortcut('Tab', i % 2 == 0)
        print(json.dumps(dict(scale=monitor['scale'], switch_ms=visible(colors[i % 2], start))))
finally:
    for task in reversed(tasks):
        if call('control', id=task).get('result') is False:
            start = time.monotonic()
            shortcut('r', True)
            assert call('snapshot', id=task)['result'] in ('Jade', 'Indigo')
            print(json.dumps(dict(return_ms=round(1000 * (time.monotonic() - start)))))
        assert call('finish', id=task, keep=[])['result']
