"""Verify the CLI on two USGS 3DEP LiDAR samples with an exhaustive NumPy scan."""

import argparse
import csv
import hashlib
import io
import math
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
from urllib.request import urlopen

import laspy
import numpy as np


BASE = "https://s3-us-west-2.amazonaws.com/usgs-lidar-public/CA_SanBern_EMRI_1_2021/ept-data/"
NODES = {
    "4-11-1-7": "f1854aa4ff070381185e3603c91a02528e9191d250298af91e50179171576c44",
    "4-13-11-7": "5bfdc127bc979557a7275037c6a505d3fa9a82f6741adf3ba4935390fc51576c",
}
COUNTS = (1, 3, 8, 16, 32)
HEADER = ["query", "rank", "x_mm", "y_mm", "z_mm", "distance_m"]


def load(directory, node, download):
    path = directory / (node + ".laz")
    if path.exists():
        data = path.read_bytes()
    elif download:
        with urlopen(BASE + path.name, timeout=60) as response:
            data = response.read()
    else:
        raise FileNotFoundError(f"{path} missing. Pass --download to cache the two samples.")
    if hashlib.sha256(data).hexdigest() != NODES[node]:
        raise ValueError(f"{node} does not match the reference SHA-256")
    if not path.exists():
        directory.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as file:
            file.write(data)
    return laspy.read(io.BytesIO(data))


def addresses(las):
    # The pinned nodes use whole-metre offsets and centimetre steps. Compute
    # millimetres from raw LAS integers, independently of GeoCPU's decoder.
    if not np.all(las.header.scales == 0.01) or not np.all(las.header.offsets % 1 == 0):
        raise ValueError("unexpected LAS scale or offset")
    raw = np.column_stack((las.X, las.Y, las.Z)).astype(np.int64)
    return raw * 10 + las.header.offsets.astype(np.int64) * 1000


def probes(keys):
    q = keys[np.linspace(0, len(keys) - 1, 64, dtype=int)].copy()
    q[1::2] += [173, -239, 407]
    # The midpoint of a key and its closest neighbour forces a tie for first.
    seed = keys[len(keys) // 2]
    d2 = np.sum((keys - seed) ** 2, axis=1)
    other = keys[np.argsort(d2, kind="stable")[1]]
    q[0] = (seed + other) // 2
    return q


def brute_force(keys, queries):
    # Even the sum of three squared 1e9 mm differences fits in signed i64.
    if np.max(np.ptp(keys, axis=0)) > 1_000_000_000:
        raise ValueError("reference scan expects a local cloud")
    for query in queries:
        diff = keys - query
        if np.max(np.abs(diff)) > 1_000_000_000:
            raise ValueError("reference scan expects local queries")
        d2 = np.sum(diff * diff, axis=1)
        # np.unique sorted the input by XYZ. Stable sorting preserves ties.
        top = np.argsort(d2, kind="stable")[:max(COUNTS)]
        yield [(keys[i].tolist(), int(d2[i])) for i in top]


def check_output(data, expected, k):
    rows = csv.reader(io.StringIO(data.decode("utf-8")))
    if next(rows, None) != HEADER:
        raise AssertionError("incorrect CSV header")
    for i, answers in enumerate(expected):
        for rank, (key, d2) in enumerate(answers[:k], 1):
            row = next(rows, [])
            if len(row) != 6 or list(map(int, row[:5])) != [i, rank, *key]:
                raise AssertionError(f"query {i} rank {rank}: expected {key}, got {row}")
            if not math.isclose(float(row[5]), math.sqrt(d2) / 1000, rel_tol=1e-14):
                raise AssertionError(f"query {i} rank {rank}: wrong distance {row[5]}")
    if next(rows, None) is not None:
        raise AssertionError("unexpected extra result")


def check_vm(binary, work, points, queries, expected):
    # Each pinned selection fits the VM's 65,536 literals. Preserve duplicate
    # writes and trigger indexing before the final seven source rows arrive.
    program = work / "neighbors.geo"
    with program.open("w", encoding="utf-8") as file:
        for i, (x, y, z) in enumerate(points.tolist(), 1):
            file.write(f"POINT P0 1 {x} {y} {z}\nSTORE P0 P0\n")
            if i in (len(points) * 3 // 4, len(points) - 7):
                file.write("GNEAR P1 P0\n")
        for x, y, z in queries:
            file.write(f"POINT P0 1 {x} {y} {z}\nGKNN P0 P0 16\n")
    trace = subprocess.check_output([binary, program], text=True)
    results = [line.split(" GKNN ", 1)[1].strip() for line in trace.splitlines() if " GKNN " in line]
    if len(results) != len(expected):
        raise AssertionError("incorrect number of GKNN instructions")
    for i, (got, ranks) in enumerate(zip(results, expected)):
        want = " | ".join(f"P{r} = F1 {key} mm" for r, (key, _) in enumerate(ranks[:16]))
        if got != want:
            raise AssertionError(f"VM query {i}: expected {want}, got {got}")
    return len(results) * 16


def verify(binary, node, las, work, timings):
    source = work / "points.las"
    query_file = work / "queries.csv"
    las.write(source)
    points = addresses(las)
    total = vm_total = 0
    for ground in (False, True):
        selected = points[np.asarray(las.classification) == 2] if ground else points
        keys = np.unique(selected, axis=0)
        queries = probes(keys)
        expected = list(brute_force(keys, queries))
        if expected[0][0][1] != expected[0][1][1]:
            raise AssertionError("missing midpoint tie")
        np.savetxt(query_file, queries, delimiter=",", fmt="%d", header="x_mm,y_mm,z_mm", comments="")
        flags = ["--las-metres"] + (["--class", "2"] if ground else [])
        label = "class 2" if ground else "all"
        print(f"{node} {label}: {len(selected)} rows, {len(keys)} distinct, {len(queries)} queries")
        vm_total += check_vm(binary, work, selected, queries, expected)
        for k in COUNTS:
            cmd = [binary, "knn", source, query_file, str(k), *flags]
            data = subprocess.check_output(cmd)
            check_output(data, expected, k)
            total += len(queries) * k
            if timings and k == 8:
                times = []
                for _ in range(7):
                    start = time.perf_counter()
                    again = subprocess.check_output(cmd)
                    times.append((time.perf_counter() - start) * 1000)
                    if again != data:
                        raise AssertionError("output changed during timing")
                print(f"  K=8 end to end: {statistics.median(times):.3f} ms "
                      f"({min(times):.3f}..{max(times):.3f})")
    return total, vm_total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--directory", type=Path, default=Path("target/knn"))
    parser.add_argument("--download", action="store_true", help="cache missing USGS LAZ files")
    parser.add_argument("--time", action="store_true", help="time seven additional K=8 CLI runs")
    args = parser.parse_args()
    total = vm_total = 0
    with tempfile.TemporaryDirectory() as work:
        for node in NODES:
            las = load(args.directory, node, args.download)
            count, vm_count = verify(args.binary.resolve(), node, las, Path(work), args.time)
            total += count
            vm_total += vm_count
    print(f"Verified {total} ranked CLI addresses and distances for K={COUNTS}")
    print(f"Verified {vm_total} GKNN register results for K=16")


if __name__ == "__main__":
    main()
