"""Measure a dedicated empty instance. Pass its PID and select its test profile."""
import concurrent.futures
import json
import os
import socket
import sys
import time
import psutil

root = psutil.Process(int(sys.argv[1]))
assert root.name() == 'omaspaces-cef'
path = os.environ['XDG_RUNTIME_DIR'] + '/omaspaces-' + os.environ['OMASPACES_PROFILE'] + '.sock'


def call(op, **kwargs):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(20)
        s.connect(path)
        s.sendall(json.dumps(dict(op=op, **kwargs)).encode() + b'\n')
        return json.loads(s.makefile().readline())['result']


def measure():
    group = [root, *root.children(recursive=True)]
    pss = cpu = 0
    for p in group:
        try:
            pss += p.memory_full_info().pss
            t = p.cpu_times()
            cpu += t.user + t.system
        except psutil.NoSuchProcess:
            continue
    return dict(processes=len(group), pss_mib=round(pss/1048576), cpu_s=round(cpu, 3))


assert not call('list')
tasks = []
for count in [1, 8, 32, 1]:
    while len(tasks) < count - 1:
        key = call('create', name='resource')
        tasks.append(key)
        call('goto', id=key, arg='data:text/html,<button>Ready</button>')
    while len(tasks) > count - 1:
        call('finish', id=tasks.pop(), keep=[])
    time.sleep(60)
    print(json.dumps(dict(tabs=count, idle=measure())), flush=True)
    for workers in [1, 4]:
        if workers > len(tasks):
            continue
        def read(key):
            for _ in range(50):
                assert call('snapshot', id=key) == 'Ready'
        start = time.monotonic()
        with concurrent.futures.ThreadPoolExecutor(workers) as pool:
            list(pool.map(read, tasks[:workers]))
        print(json.dumps(dict(tabs=count, workers=workers, ms=round(1000*(time.monotonic()-start)),
                              loaded=measure())), flush=True)
