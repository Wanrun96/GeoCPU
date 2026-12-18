"""Cross-check GeoCPU against a pinned copy of laspy's simple.las fixture."""
from hashlib import sha256
from io import StringIO
from pathlib import Path
import subprocess
import sys
import tempfile

import laspy
import numpy as np


DIGEST = "a0570ef57b685b77a6d3e3992cbdfeecdb2c3065d3780bbeaba490818258b734"


def verify(binary, fixture):
    if sha256(fixture.read_bytes()).hexdigest() != DIGEST:
        raise ValueError("Expected the simple.las fixture described in docs/benchmark.md")
    cloud = laspy.read(fixture)
    xyz = np.rint(cloud.xyz * 1000).astype(np.int64)
    center = np.rint(xyz.mean(axis=0)).astype(np.int64)
    x, y, z = center
    squared = ((xyz - center) ** 2).sum(axis=1)
    upper = center + 1_000_000
    tasks = [
        ("GDIST D0 P0 P1", np.sqrt(squared) / 1000),
        ("RADIUS R1 1000000\nGWITHIN F0 P0 P1 R1", squared <= 1_000_000**2),
        (f"POINT P2 1 {upper[0]} {upper[1]} {upper[2]}\n"
         "GBOUND B3 P1 P2\nGINSIDE F0 P0 B3",
         ((xyz >= center) & (xyz <= upper)).all(axis=1)),
    ]
    with tempfile.TemporaryDirectory() as work:
        source = Path(work) / "check.geo"
        for code, expected in tasks:
            source.write_text(f"POINT P1 1 {x} {y} {z}\n{code}\n", encoding="utf-8")
            for cls in [None, *np.unique(cloud.classification)]:
                cmd = [binary, "batch", str(source), str(fixture), "--las-metres"]
                rows = np.arange(len(cloud))
                if cls is not None:
                    cmd += ["--class", str(cls)]
                    rows = rows[np.asarray(cloud.classification) == cls]
                data = subprocess.check_output(cmd, text=True)
                actual = np.loadtxt(StringIO(data), delimiter=",", skiprows=1, ndmin=2)
                np.testing.assert_array_equal(actual[:, 0], rows)
                np.testing.assert_allclose(actual[:, 1], expected[rows], rtol=0, atol=1e-10)
            print(code.splitlines()[-1], "verified on", len(cloud), "rows and each class")


if __name__ == "__main__":
    verify(sys.argv[1], Path(sys.argv[2]))
