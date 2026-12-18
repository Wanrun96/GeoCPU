#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
case "${1:-}" in
    ""|--synth|--gates) ;;
    *) echo "usage: sh rtl/check.sh [--synth|--gates]" >&2; exit 2 ;;
esac
mkdir -p target/rtl
cargo run --quiet --locked --offline --example rtl_vectors > target/rtl/vectors.hex
iverilog -g2012 -Wall -s tb -o target/rtl/test rtl/tb.sv rtl/geo_filter.sv
vvp target/rtl/test
if [ -n "${1:-}" ]; then
    yosys -ql target/rtl/synth.log -p '
        read_verilog -sv rtl/geo_filter.sv
        synth_xilinx -family xc7 -top geo_filter -noiopad
        check -assert
        stat
        write_verilog -noattr target/rtl/mapped.v
    '
    tail -n 40 target/rtl/synth.log
fi
if [ "${1:-}" = "--gates" ]; then
    cells=${XILINX_CELLS:-"$(dirname "$(command -v yosys)")/../share/yosys/xilinx/cells_sim.v"}
    if [ ! -f "$cells" ]; then
        echo "Set XILINX_CELLS to Yosys xilinx/cells_sim.v" >&2
        exit 1
    fi
    iverilog -g2012 -s tb -o target/rtl/gates rtl/tb.sv target/rtl/mapped.v "$cells"
    vvp target/rtl/gates
fi
