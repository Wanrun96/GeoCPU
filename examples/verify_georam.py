"""Check interleaved STORE/GNEAR/LOAD traces using unbounded Python integers."""
import argparse
import heapq
from pathlib import Path
import random
import subprocess
import tempfile


def verify(binary, knn=False):
    rng = random.Random(2026)
    lo, hi = -(1 << 63), (1 << 63) - 1
    frames = {}
    source, expected = [], []

    def point(reg, frame, xyz):
        x, y, z = xyz
        source.append(f"POINT P{reg} {frame} {x} {y} {z}")

    def store(frame, address, value):
        frames.setdefault(frame, {})[address] = value
        point(0, frame, address)
        point(1, frame, value)
        source.append("STORE P0 P1")

    def probe(frame, xyz):
        def rank(key):
            return sum((a - b) ** 2 for a, b in zip(key, xyz)), key

        data = frames[frame]
        count = min(len(data), 1 + (len(expected) // 3) % 16) if knn else 1
        keys = heapq.nsmallest(count, data, key=rank)
        best = keys[0]
        point(2, frame, xyz)
        source.extend(["GNEAR P3 P2", "LOAD P4 P3"])
        expected.append(f"GNEAR P3 = F{frame} {list(best)} mm")
        expected.append(f"LOAD P4 = F{frame} {list(data[best])} mm")
        if knn:
            # The output range can include P2. The next store rebinds P0 and P1.
            source.append(f"GKNN P0 P2 {count}")
            writes = [f"P{i} = F{frame} {list(key)} mm" for i, key in enumerate(keys)]
            expected.append("GKNN " + " | ".join(writes))

    # A 130-bit tie, a new winner on X, then a replacement of its value.
    for i in range(129):
        store(1, (hi, hi, hi - i), (0, i, 0))
    probe(1, (lo, lo, lo))
    for value in [(1, 0, 0), (2, 0, 0)]:
        store(1, (hi - 128, hi, hi), value)
        probe(1, (lo, lo, lo))

    def random_point():
        return tuple(rng.randint(lo, hi) for _ in range(3))

    for i in range(2048):
        frame = 1 + i % 2
        key = random_point()
        store(frame, key, random_point())
        if i % 7 == 0:
            store(frame, key, random_point())
        probe(frame, key if i % 5 == 0 else random_point())

    with tempfile.TemporaryDirectory() as work:
        program = Path(work) / "updates.geo"
        program.write_text("\n".join(source), encoding="utf-8")
        trace = subprocess.check_output([binary, program], text=True)
    actual = [
        " ".join(line.split("]", 1)[1].split())
        for line in trace.splitlines()
        if " GNEAR " in line or " LOAD " in line or " GKNN " in line
    ]
    if len(actual) != len(expected):
        raise AssertionError(f"expected {len(expected)} results, got {len(actual)}")
    width = 3 if knn else 2
    for i, (got, want) in enumerate(zip(actual, expected)):
        if got != want:
            raise AssertionError(f"query {i // width}: {got}, expected {want}")
    print(f"Verified {len(expected) // width} nearest keys and loaded values in two frames")
    if knn:
        ranks = sum(line.count(" = ") for line in actual[2::3])
        print(f"Verified {ranks} GKNN results across the full i64 range")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary")
    parser.add_argument("--knn", action="store_true", help="also check GKNN in GeoCPU 2.2")
    args = parser.parse_args()
    verify(args.binary, args.knn)
