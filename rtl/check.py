"""Check both the streaming filter and the programmable GeoCPU core."""

import argparse
import os
from pathlib import Path
from shutil import which
import subprocess


ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target" / "rtl"
TESTS = [("tb", "rtl_vectors", "vectors.hex"), ("tb_core", "core_vectors", "core.hex")]


def run(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def simulate(top, sources, label):
    path = OUT / (top + "-" + label)
    run("iverilog", "-g2012", "-s", top, "-o", path, "rtl/" + top + ".sv", *sources)
    run("vvp", path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--synth", action="store_true", help="map to Xilinx 7 Series cells")
    parser.add_argument("--gates", action="store_true", help="also simulate the mapped core")
    args = parser.parse_args()
    OUT.mkdir(exist_ok=True, parents=True)
    for top, example, data in TESTS:
        with (OUT / data).open("wb") as file:
            run("cargo", "run", "--quiet", "--locked", "--offline", "--example", example, stdout=file)
        simulate(top, ["rtl/geo_filter.sv", "rtl/geo_core.sv"], "rtl")
    if args.synth or args.gates:
        run("yosys", "-ql", "target/rtl/core-synth.log", "-p",
            "read_verilog -sv rtl/geo_filter.sv rtl/geo_core.sv; "
            "synth_xilinx -family xc7 -top geo_core -noiopad; check -assert; stat; "
            "write_verilog -noattr target/rtl/core-mapped.v")
        log = (OUT / "core-synth.log").read_text(encoding="utf-8", errors="replace")
        print(log.rsplit("=== design hierarchy ===", 1)[-1].split("Executing Verilog backend")[0])
    if args.gates:
        share = Path(which("yosys")).resolve().parent.parent / "share" / "yosys"
        cells = Path(os.environ.get("XILINX_CELLS", share / "xilinx" / "cells_sim.v"))
        if not cells.is_file():
            raise SystemExit("Set XILINX_CELLS to the path of xilinx/cells_sim.v")
        for top, _, _ in TESTS:
            simulate(top, [OUT / "core-mapped.v", cells.resolve()], "gates")


if __name__ == "__main__":
    main()
