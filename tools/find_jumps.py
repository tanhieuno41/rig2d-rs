"""Find bones whose motion has an isolated spike between adjacent frames.

Animation legitimately snaps: a hand-tuned ease holds a value then plunges, and the
frames inside that plunge are all fast. A bug looks different — one frame leaps while
the frames on either side are calm. So each step is judged against the *neighbouring*
steps, not against the whole animation.
"""
import statistics
import sys


def load(path):
    frames, names = [], []
    cur = None
    for line in open(path, encoding='utf-8-sig'):
        line = line.rstrip('\n')
        if not line.strip():
            continue
        if line.startswith('#'):
            cur = []
            frames.append(cur)
            continue
        parts = line.split('\t')
        if len(parts) < 7:
            parts = line.split()
        if len(parts) < 7 or cur is None:
            continue
        cur.append((parts[0], [float(x) for x in parts[1:7]]))
        if len(frames) == 1:
            names.append(parts[0])
    return frames, names


def main():
    path = sys.argv[1]
    ratio_limit = float(sys.argv[2]) if len(sys.argv) > 2 else 4.0
    floor = float(sys.argv[3]) if len(sys.argv) > 3 else 2.0
    frames, names = load(path)
    if len(frames) < 5:
        print('need at least five frames')
        return
    print(f'{len(frames)} frames, {len(names)} bones')

    flagged = []
    for b in range(len(names)):
        steps = []
        for f in range(1, len(frames)):
            a, c = frames[f - 1][b][1], frames[f][b][1]
            steps.append(((c[0] - a[0]) ** 2 + (c[1] - a[1]) ** 2) ** 0.5)
        for i, step in enumerate(steps):
            if step < floor:
                continue
            around = [steps[j] for j in range(max(0, i - 4), min(len(steps), i + 5)) if j != i]
            if len(around) < 2:
                continue
            local = statistics.median(around)
            ratio = step / local if local > 1e-6 else float('inf')
            if ratio >= ratio_limit:
                flagged.append((ratio, step, local, names[b], i))

    flagged.sort(reverse=True)
    if not flagged:
        print('no isolated spikes — motion is smooth')
        return
    print(f'\n{"bone":<26} {"step":>10} {"neighbours":>11} {"ratio":>7}  frame')
    for ratio, step, local, name, i in flagged[:14]:
        print(f'{name:<26} {step:>10.3f} {local:>11.3f} {ratio:>7.1f}  #{i + 1}')
    print(f'\n{len(flagged)} spikes')


if __name__ == '__main__':
    main()
