"""Run python3 docs/benchmarks/metal-picture.py to reproduce the Metal picture table.

Each CSV record contains one run's medians for unchanged frames 21–140
or edit/undo frames 161–280. The three builds ran in rotating order within
each round. Pair by round before taking the median of the differences.
"""

import csv
from pathlib import Path
from statistics import median

base, shared, split = '09f3d69c', '1d250454', 'facbaf9c'
with Path(__file__).with_name('metal-picture-2026-12-31.csv').open() as source:
    rows = list(csv.DictReader(source))

print('Trace Frames GPU(base/shared/split) ΔGPU Slower ΔSubmit ΔCPU (µs)')
for trace in ('rows', 'rows_picture'):
    for frames in ('unchanged', 'edit'):
        runs = {(int(r['round']), r['build']): r for r in rows
                if r['trace'] == trace and r['frames'] == frames}

        def samples(build, metric):
            return [float(runs[i, build][metric]) for i in range(1, 25)]

        def delta(metric):
            return [a - b for a, b in zip(samples(split, metric), samples(base, metric))]

        gpu = delta('gpu_us')
        print(trace, frames,
              '/'.join(f"{median(samples(b, 'gpu_us')):.3f}" for b in (base, shared, split)),
              f'{median(gpu):+.3f}', f'{sum(d > 0 for d in gpu)}/24',
              f"{median(delta('submit_us')):+.3f}", f"{median(delta('cpu_us')):+.3f}")
