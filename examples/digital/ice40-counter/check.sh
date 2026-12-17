#!/bin/sh
# Reference fixture only. This script never connects to or programs hardware.
set -eu
export LC_ALL=C
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
out=$(mktemp -d "${TMPDIR:-/tmp}/opencircuit-ice40.XXXXXX")
printf 'Artifacts: %s\n' "$out"
cd "$out"
for f in counter_led.v tb_counter.v tb_four_state.v icestick.pcf; do cp "$src/$f" .; done
: "${IVL_CELLS_SIM:?Set IVL_CELLS_SIM to the pinned Yosys share/yosys/ice40/cells_sim.v path}"
NEXTPNR=${NEXTPNR:-nextpnr-ice40}
iverilog -g2012 -s tb_four_state -o four.vvp tb_four_state.v
vvp -N four.vvp >four.log
iverilog -g2012 -s tb_counter -o counter.vvp counter_led.v tb_counter.v
vvp -N counter.vvp >rtl.log
yosys -Q -T -l synth.log -p 'synth_ice40 -top counter_led -json counter.json; write_verilog -noattr mapped.v' counter_led.v >yosys.stdout
iverilog -g2012 -s tb_counter -o mapped.vvp "$IVL_CELLS_SIM" mapped.v tb_counter.v
vvp -N mapped.vvp >mapped.log

route() {
    tag=$1
    if ! "$NEXTPNR" --hx1k --package tq144 --freq 12 --threads 1 --seed 23         --pcf "$tag.pcf" --json counter.json --asc "$tag.asc"         --report "$tag.timing.json" >"$tag.log" 2>&1; then
        # Some releases leave a valid-looking .asc even on a timing error.
        return 1
    fi
    python3 - "$tag.timing.json" <<'PY'
import json, math, sys

with open(sys.argv[1], encoding="utf-8") as report:
    results = json.load(report)
clocks = results["fmax"]
assert len(clocks) == 1, f"missing or unexpected clocks: {clocks}"
clock, data = next(iter(clocks.items()))
target, achieved = data["constraint"], data["achieved"]
assert clock.startswith("clk$"), f"unexpected clock: {clock}"
assert math.isclose(target, 12.0, abs_tol=0.001), f"wrong physical clock: {target}"
assert math.isfinite(achieved) and achieved >= target, f"timing failed: {data}"
resources = results["utilization"]["ICESTORM_LC"]
assert 0 < resources["used"] <= resources["available"], resources
print(f"{clock}: estimated {achieved:.2f} MHz vs 12.00 MHz; logic cells {resources['used']}/{resources['available']}")
PY
    [ "$?" -eq 0 ] || return 1
    icepack "$tag.asc" "$tag.bin"
}

route icestick
cp icestick.pcf repeat.pcf
route repeat
cmp icestick.bin repeat.bin
iceunpack icestick.bin roundtrip.asc
icepack roundtrip.asc roundtrip.bin
cmp icestick.bin roundtrip.bin

grep -v 'set_io led' icestick.pcf >missing-led.pcf
sed 's/set_frequency clk 12/set_frequency clk 1000/' icestick.pcf >impossible.pcf
for case in missing-led impossible; do
    if route "$case"; then printf 'Unexpected success: %s\n' "$case" >&2; exit 1; fi
    test ! -e "$case.bin"
done
grep 'unconstrained' missing-led.log
grep 'FAIL at 1000' impossible.log
sha256sum icestick.bin
grep '^PASS' four.log rtl.log mapped.log
printf 'PASS: same-seed and pack/unpack repeatability; invalid runs produced no bitstream\n'
