"""Shared process-tree samples for isolated CEF and Chromium runs."""
from pathlib import Path
import psutil


def drm_memory(group):
    # Count each DRM client only once, including descriptors shared across forks.
    seen = set()
    totals = {}
    for process in group:
        try:
            for info in Path(f'/proc/{process.pid}/fdinfo').iterdir():
                fields = dict(line.split(':', 1) for line in info.read_text().splitlines() if ':' in line)
                if 'drm-client-id' not in fields:
                    continue
                client = (fields.get('drm-pdev'), fields['drm-client-id'])
                if client in seen:
                    continue
                seen.add(client)
                for key, value in fields.items():
                    if key.startswith('drm-memory-') and value.endswith(' KiB'):
                        totals[key] = totals.get(key, 0) + int(value.split()[0])
        except OSError:
            continue
    return totals or None

def measure(root):
    group = [root, *root.children(recursive=True)]
    pss = cpu = 0
    for p in group:
        try:
            pss += p.memory_full_info().pss
            t = p.cpu_times()
            cpu += t.user + t.system
        except psutil.NoSuchProcess:
            continue
    return dict(processes=len(group), drm_kib=drm_memory(group), pss_mib=round(pss/1048576), cpu_s=round(cpu, 3))
