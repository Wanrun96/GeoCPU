"""Check reconstructed OBJ shells and class-6 overlap using verify_surfaces.py inputs."""

import argparse
from collections import Counter
import csv
import hashlib
import os
from pathlib import Path
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter


def rows(path):
    with path.open(encoding="utf-8", newline="") as file:
        yield from csv.DictReader(file)


def xyz(row):
    return tuple(int(row[c]) for c in ("x_mm", "y_mm", "z_mm"))


def check_mesh(folder):
    # Every undirected edge must be used exactly twice, in opposite directions.
    directed = Counter()
    vertices = []
    volume = 0.0
    with (folder / "model.obj").open(encoding="utf-8") as file:
        for line in file:
            group, *fields = line.split()
            if group == "v":
                vertices.append(tuple(map(float, fields)))
            if group != "f":
                continue
            ids = [int(x) - 1 for x in fields]
            assert len(ids) in (3, 4) and len(ids) == len(set(ids))
            assert 0 <= min(ids) <= max(ids) < len(vertices)
            directed.update(zip(ids, ids[1:] + ids[:1]))
            # Oriented tetrahedron volume. Triangulate each wall quad.
            a, b, c = vertices[ids[0]]
            for j in range(1, len(ids)-1):
                d, e, f = vertices[ids[j]]
                g, h, i = vertices[ids[j+1]]
                volume += (a*(e*i-f*h) - b*(d*i-f*g) + c*(d*h-e*g)) / 6
    wrong = [(a, b) for (a, b), n in directed.items() if n != 1 or directed[b, a] != 1]
    if wrong:
        raise AssertionError(f"{len(wrong)} invalid edges, first {wrong[:4]}")
    stats = list(rows(folder / "buildings.csv"))
    expected = sum(float(r["volume_m3"]) for r in stats)
    assert abs(volume-expected) < 1e-5 * max(1, len(stats)), (volume, expected)
    print(f"  {len(stats)} shells, {len(vertices)} vertices, {volume:.2f} m3")


def time_first_node(binary, folder):
    """Include process startup, decoding, fitting, triangulation and all output files."""
    times = {1: [], 4: []}
    checksums = set()
    for iteration in range(6):
        for workers in ((1, 4) if iteration % 2 == 0 else (4, 1)):
            with TemporaryDirectory(dir=folder.parent) as tmp:
                out = Path(tmp) / "model"
                start = perf_counter()
                subprocess.run([binary, "reconstruct", folder / "points.las", out,
                                "--ground", folder / "ground.csv", "--las-metres"],
                               check=True, stdout=subprocess.DEVNULL,
                               env=dict(os.environ, RAYON_NUM_THREADS=str(workers)))
                elapsed = perf_counter() - start
                if iteration:
                    times[workers].append(elapsed)
                checksums.add(tuple((f.name, hashlib.sha256(f.read_bytes()).digest())
                                    for f in sorted(out.iterdir())))
    if len(checksums) != 1:
        raise AssertionError("different outputs across thread counts")
    for n, values in times.items():
        print(f"Workers {n}: median {median(values):.4f}s, range {min(values):.4f} to {max(values):.4f}s")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--time", action="store_true", help="compare 1 and 4 workers on the first input")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    totals = Counter()
    for folder in sorted(args.inputs.iterdir()):
        if not (folder / "reference.csv").is_file():
            continue
        if args.time and not totals:
            time_first_node(args.binary.resolve(), folder)
        out = args.output / folder.name
        start = perf_counter()
        subprocess.run([args.binary.resolve(), "reconstruct", folder / "points.las", out,
                        "--ground", folder / "ground.csv", "--las-metres"], check=True)
        print(f"{folder.name} elapsed {perf_counter()-start:.3f}s")
        candidates = set(map(xyz, rows(out / "candidates.csv")))
        labels = {xyz(p): int(r["class"]) for p, r in zip(rows(folder / "points.csv"),
                  rows(folder / "reference.csv"), strict=True)}
        assert candidates <= labels.keys()
        reference = {p for p, label in labels.items() if label == 6}
        counts = Counter(tp=len(candidates & reference), predicted=len(candidates),
                         reference=len(reference), total=len(labels),
                         vegetation=sum(labels[p] in (3, 4, 5) for p in candidates))
        print(" ", dict(counts))
        totals.update(counts)
        check_mesh(out)
    print("Combined", dict(totals))
    if not totals["predicted"] or not totals["reference"]:
        raise ValueError("missing candidates or reference labels")
    print(f"Precision {totals['tp']/totals['predicted']:.3%}, recall {totals['tp']/totals['reference']:.3%}")


if __name__ == "__main__":
    main()
