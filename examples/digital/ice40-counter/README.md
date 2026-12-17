# iCEstick counter adapter qualification fixture

This original example checks four-state simulation and an offline RTL-to-iCE40 build. It uses the Lattice iCEstick's 12 MHz oscillator (pin 21) and LED1 (pin 99), for the HX1K-TQ144 only. It does not program a device or establish support in OpenCircuit.

## Run

Use versions validated together: Icarus 12.0, Yosys 0.52, nextpnr iCE40 0.7 with its matching iCE40 chip database, IceStorm (2025-02-07 snapshot), and Python 3. Install them in your selected local toolchain or a disposable development image. Point to that Yosys install's iCE40 simulation library:

```sh
IVL_CELLS_SIM=/path/to/share/yosys/ice40/cells_sim.v sh ./check.sh
```

The script uses a fresh directory and checks X/Z and sequential semantics, all cycles of the RTL and mapped counter through rollover, 12 MHz static timing, repeatability of the packed bitstream, and rejection of missing or impossible constraints. Failed routes may leave an intermediate `.asc`; the script never packs those. No generated binaries or logs belong in this fixture directory.

See [the digital and FPGA backlog](../../../docs/backlog/digital-fpga.md) for the independent receipt and physical validation still required.

### Validated tool inputs

Debian trixie amd64 reference packages (SHA-256 of the package files, not redistributed here):

| Package version | SHA-256 |
|---|---|
| `iverilog_12.0-2+b1` | `febe027d2d3f5a7e570844d55758339ab5490acc09f404f214a8719d89d07056` |
| `yosys_0.52-2` | `c950e58a1f554546a91602e5124eb05019a92040e57b0aaa43cf33b032ee9c40` |
| `yosys-abc_0.52-2` | `f54c92c5ce88959f6aedc71c7b01eaf2b39d6c8c3e5f02784b6ce24736dc50e4` |
| `nextpnr-ice40_0.7-1+b2` | `1843c76aa004b496d621ab3a5a6d29fc9e8a77d2bfa94b78ab201e1c124c6c78` |
| `nextpnr-ice40-chipdb_0.7-1+b2` | `d2d1f189dcc71f9add5b8e033f969207c25c48240ac2b1609ff4e09be8d6dc66` |
| `fpga-icestorm_0~20250207git7fbf8c0+dfsg1-1` | `0110d951ad07ba606c2bcc84992c42dd5212dac460c9533f806fe4102ad129c5` |
| `fpga-icestorm-chipdb_0~20250207git7fbf8c0+dfsg1-1` (all) | `91a86bbe689374612333fea6f000a229382cd5572e9d2d69cd505b186c24e9f5` |

The placed-and-routed fixture is compared within a pinned tool setup and a fixed seed. A new build or package revision can legitimately differ in bytes and estimated timing; that is not a replacement for functional and timing checks.
