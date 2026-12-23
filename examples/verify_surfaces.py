"""Check GeoCPU surface estimates on three labelled Illinois USGS 3DEP EPT nodes."""

import argparse
from collections import Counter
import csv
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
from urllib.request import urlopen

import laspy
import numpy as np
from pyproj import Transformer


BASE = "https://s3-us-west-2.amazonaws.com/usgs-lidar-public/USGS_LPC_IL_WestCentral_2017_LAS_2019/ept-data/"
NODES = {
    "10-764-371-511": "34b3b92f0c393eced8706e0d9929dba09978c74773db68885d4f73b96b30df82",
    "11-1511-747-1023": "29226e8964abe501d4728f9116aaaf78025e10c7273cc776f3f507d1df53d49d",
    "11-1524-707-1023": "d55a4398a630855d4208da0be7dac257bb2800c328b786af15933d52a99e63f6",
}
K = 16
VALIDATION = {
    "10-764-370-511": "a3dbfca4ac2d69d99a409f10606da44d0d59d386467fa08d7fc72a81779745e2",
    "11-1511-746-1023": "8e0ca83c2209a08ddffe88e10f0de7a70fdb81e779485dca304f59d493a68493",
    "11-1524-706-1023": "897121772dfcd02b33ee14b5df466240187606a0a3ef1b418824b173f12d4a28",
}
HOLDOUT = {
    "10-764-372-511": "9259423bb2586dfc0b39ba360386bef41cd5e2f75cf8a43d30a83676f6adb7aa",
    "11-1511-748-1023": "f7b406af727ff13eb8ea294c50904a235fa53e757f22bd420a5324061943e5ec",
    "11-1524-708-1023": "97fb40e833aa468d3cfd49a6959eed3d5a1e82422b53389004ebdc19f199dec8",
}
HEADER = "x_mm,y_mm,z_mm"


def load(node, directory, download):
    path = directory / (node + ".laz")
    if path.exists():
        data = path.read_bytes()
    elif download:
        with urlopen(BASE + path.name, timeout=60) as response:
            data = response.read()
    else:
        raise FileNotFoundError(f"{path} missing. Pass --download to cache the samples.")
    if hashlib.sha256(data).hexdigest() != (NODES | VALIDATION | HOLDOUT)[node]:
        raise ValueError(f"{node} does not match the reference SHA-256")
    if not path.exists():
        directory.mkdir(parents=True, exist_ok=True)
        with path.open("xb") as file:
            file.write(data)
    las = laspy.read(io.BytesIO(data))
    # Local grid in UTM zone 16N, retaining the survey's heights in metres.
    x, y = Transformer.from_crs(3857, 32616, always_xy=True).transform(las.x, las.y)
    xyz = np.rint(np.column_stack((x, y, las.z)) * 1000).astype(np.int64)
    keys, first, inverse = np.unique(xyz, axis=0, return_index=True, return_inverse=True)
    codes = np.asarray(las.classification)
    labels = codes[first].copy()
    # Do not pick a class arbitrarily at collocated, conflicting returns.
    inverse = inverse.ravel()
    labels[inverse[labels[inverse] != codes]] = 0
    controls = np.zeros(len(keys), dtype=bool)
    controls[np.flatnonzero(labels == 2)[::32]] = True
    print(f"{node}: rows={len(las)} unique={len(keys)} controls={controls.sum()}")
    return keys[~controls], labels[~controls], keys[controls]


def save_cloud(work, keys, controls):
    for name, points in [("points", keys), ("ground", controls)]:
        np.savetxt(work / (name + ".csv"), points, fmt="%d", delimiter=",", header=HEADER, comments="")
    # Give the classifier XYZ only. No test labels are present in either input.
    header = laspy.LasHeader(point_format=1, version="1.2")
    header.scales = np.full(3, 0.001)
    base = keys.min(axis=0) // 1000
    header.offsets = base.astype(float)
    cloud = laspy.LasData(header)
    cloud.X, cloud.Y, cloud.Z = ((keys - base * 1000).astype(np.int32)).T
    cloud.write(work / "points.las")


def check_fit(keys, controls, query, row):
    # Local differences are below 1 km. Stable sorting preserves XYZ order.
    if np.max(np.ptp(keys, axis=0)) > 1_000_000:
        raise ValueError("unexpected extent")
    delta = keys - query
    d2 = np.sum(delta * delta, axis=1)
    near = delta[np.argsort(d2, kind="stable")[:K]].astype(float)
    centered = near - near.mean(axis=0)
    _, singular, vectors = np.linalg.svd(centered, full_matrices=False)
    if row["surface"] == "degenerate":
        raise AssertionError("unexpected degenerate sample")
    actual = np.array([float(row[f"n{axis}"]) for axis in "xyz"])
    n = vectors[-1]
    normal_error = min(np.linalg.norm(actual - n), np.linalg.norm(actual + n))
    rms_error = abs(float(row["rms_m"]) - singular[-1] / np.sqrt(K) / 1000)
    if not (actual[2] >= 0 and normal_error < 1e-8 and rms_error < 1e-10):
        raise AssertionError((query, normal_error, rms_error))
    # GeoRAM keeps the last elevation at each XY. Check the interpolation
    # against an independent stable scan in two dimensions.
    by_xy = {(x, y): z for x, y, z in controls}
    xy = np.array(list(by_xy))
    d2 = np.sum((xy - query[:2]) ** 2, axis=1)
    chosen = np.argsort(d2, kind="stable")[:4]
    chosen = chosen[d2[chosen] <= 30_000 ** 2]
    if len(chosen):
        dz = query[2] - np.array(list(by_xy.values()))[chosen]
        height = dz[0] if d2[chosen[0]] == 0 else np.average(dz, weights=1 / d2[chosen])
        if abs(float(row["above_ground_m"]) - height / 1000) > 1e-10:
            raise AssertionError("incorrect height above ground")
    elif row["above_ground_m"]:
        raise AssertionError("expected no local height reference")
    return normal_error, rms_error


def report(labels, predictions):
    totals = Counter(predictions)
    print("  labels", dict(sorted(totals.items())))
    for code, name in [(2, "terrain_candidate"), (6, "roof_candidate")]:
        full = sum(int(v == code) for v in labels)
        hits = sum(int(v == code and p == name) for v, p in zip(labels, predictions))
        print(f"  {name}: matches={hits} reference={full} predicted={totals[name]}")
        source = Counter(int(v) for v, p in zip(labels, predictions) if p == name)
        print("    source labels", dict(sorted(source.items())))
    misses = Counter(p for v, p in zip(labels, predictions) if v == 6 and p != "roof_candidate")
    print("  other decisions on class 6", dict(sorted(misses.items())))


def verify(binary, work, keys, labels, controls):
    save_cloud(work, keys, controls)
    result = work / "predictions.csv"
    cmd = [binary, "surface", work / "points.las", work / "points.csv", str(K),
           "--las-metres", "--ground", work / "ground.csv", "--rms-mm", "100"]
    with result.open("wb") as file:
        subprocess.run(cmd, check=True, stdout=file)
    sample = set(np.linspace(0, len(keys) - 1, 32, dtype=int))
    errors, predictions = [], []
    with result.open(encoding="utf-8", newline="") as file:
        for i, row in enumerate(csv.DictReader(file)):
            if int(row["query"]) != i:
                raise AssertionError("incorrect query row")
            predictions.append(row["surface"])
            if i in sample:
                errors.append(check_fit(keys, controls, keys[i], row))
    if len(predictions) != len(labels):
        raise AssertionError("wrong number of surface rows")
    report(labels, predictions)
    print(f"  {len(errors)} SVD checks, max unit vector and RMS (m) errors: {np.max(errors, axis=0)}")
    if not {"roof_candidate", "terrain_candidate"}.issubset(predictions):
        raise AssertionError("expected both types of candidate")
    np.savetxt(work / "reference.csv", labels, fmt="%d", header="class", comments="")
    return predictions


def write_viewer(folder, nodes):
    """Bundle the three previously computed predictions for offline inspection."""
    tiles = []
    for node in nodes:
        work = folder / node
        xyz = np.loadtxt(work / "points.csv", delimiter=",", skiprows=1, dtype=np.int64)
        codes = np.loadtxt(work / "reference.csv", skiprows=1, dtype=int)
        rows = []
        with (work / "predictions.csv").open(newline="", encoding="utf-8") as file:
            for i, row in enumerate(csv.DictReader(file)):
                fields = ["slope_deg", "rms_m", "above_ground_m", "nx", "ny", "nz"]
                values = [round(float(row[f]), 6) if row[f] else None for f in fields]
                rows.append([*xyz[i].tolist(), int(codes[i]), row["surface"], *values])
        tiles.append({"node": node, "points": rows})
    template = (Path(__file__).parent / "surface" / "view.html").read_text(encoding="utf-8")
    data = json.dumps(tiles, separators=(",", ":"), allow_nan=False).replace("<", "\\u003c")
    (folder / "index.html").write_text(template.replace("/*DATA*/[]", data), encoding="utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--directory", type=Path, default=Path("target/surfaces"))
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--validation", action="store_true", help="use adjacent nodes at Y minus one")
    group.add_argument("--holdout", action="store_true", help="use final evaluation nodes at Y plus one")
    parser.add_argument("--download", action="store_true", help="cache missing LAZ files")
    parser.add_argument("--output", type=Path, help="keep inputs and predictions in a new directory")
    args = parser.parse_args()
    all_labels, all_predictions = [], []
    nodes = HOLDOUT if args.holdout else VALIDATION if args.validation else NODES
    with tempfile.TemporaryDirectory() as tmp:
        folder = args.output or Path(tmp)
        if args.output:
            folder.mkdir(parents=True, exist_ok=False)
        for node in nodes:
            keys, labels, controls = load(node, args.directory, args.download)
            work = folder / node
            work.mkdir()
            predictions = verify(args.binary.resolve(), work, keys, labels, controls)
            all_labels.extend(labels)
            all_predictions.extend(predictions)
    print(f"Total queries: {len(all_labels)}")
    report(all_labels, all_predictions)
    if args.output:
        write_viewer(args.output, nodes)


if __name__ == "__main__":
    main()
