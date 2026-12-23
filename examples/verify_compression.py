"""Check LAZ/COPC decoding, including the on-disk rank of filtered points."""
from pathlib import Path
import argparse
import hashlib
import subprocess
from urllib.request import urlopen
import laspy
import numpy as np


SAMPLES = {
    "simple.copc.laz": "c94fa8dfe14ce7bff074231ce9e8aa36f7200342a4ff675c2902205f40e72728",
    "simple_with_page.copc.laz": "f99e0dc8dd57662eb83b6781cea42c66885433d3bd5dd68769303deb1dda9990",
}


def check(binary, path):
    cloud = laspy.read(path)
    scaled = cloud.xyz * 1000
    xyz = (np.sign(scaled) * np.floor(abs(scaled)+.5)).astype(np.int64)
    lo, hi = xyz.min(axis=0), xyz.max(axis=0)
    mid = (lo+hi)//2
    checks = [(lo, hi), (lo, mid), (mid, hi), (xyz[4], xyz[4]), (hi+1, hi+2)]
    n = 0
    for low, high in checks:
        mask = ((xyz >= low) & (xyz <= high)).all(axis=1)
        for code in (None, 2):
            argv = [binary, "batch", "examples/distance.geo", path, "--las-metres",
                    "--box-mm", *map(str, low), *map(str, high)]
            expected = mask
            if code is not None:
                argv += ["--class", str(code)]
                expected = mask & (cloud.classification == code)
            rows = subprocess.check_output(argv, text=True).splitlines()[1:]
            ids = [int(x.split(",")[0]) for x in rows]
            distances = [float(x.split(",")[1]) for x in rows]
            np.testing.assert_array_equal(ids, np.flatnonzero(expected))
            np.testing.assert_allclose(distances, np.linalg.norm(xyz[expected], axis=1)/1000,
                                       rtol=1e-14, atol=1e-13)
            n += len(ids)
    print(path, len(cloud), "records,", n, "selected rows checked")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--download", action="store_true")
    args = parser.parse_args()
    base = Path("target/copc")
    for name, digest in SAMPLES.items():
        path = base / name
        if not path.exists() and args.download:
            url = "https://raw.githubusercontent.com/laspy/laspy/master/tests/data/" + name
            with urlopen(url, timeout=60) as source:
                data = source.read()
            if hashlib.sha256(data).hexdigest() != digest:
                raise ValueError(f"{name} download changed")
            base.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as file:
                file.write(data)
        if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError(f"{name} hash mismatch")
        check(args.binary.resolve(), path)
    survey = Path("target/surfaces/10-764-371-511.laz")
    if survey.is_file():
        check(args.binary.resolve(), survey)


if __name__ == "__main__":
    main()
