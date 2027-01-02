# Figures after the tracks that change their height

Written once by the code of #840 (a wire that would climb over a column of stacked structures changes its height in the
channels between the columns; notation 2.2): `cargo xtask figures`, on 2026-12-25, on the decision of the owner. A change
of height adds a vertical in a channel, which may widen it by 8: when a wire gains or loses one, the columns after it move
by 8, so some figures of stability rise by design. Moved (mean): `run_step` from 2.5 to 2.7, `soak.soak` from 5.4 to 6.4,
`soak_bench.soak_bench` from 21.4 to 22.8; moved (most): `modbus_tcp.read_holding_registers` from 39 to 40; the others equal
or lower. They replace `m1-blocks-740.md` as the threshold of scenario 5 of `docs/acceptance-m1.md`, point 2: `cargo xtask
figures --against tests/figures/m1-wires-840.md` fails when a figure of stability of an example is worse now. Never
written again from the code under test.

The row of `projectile` alone was written again on 2026-12-26, on the decision of the owner (#939): the example itself
changed, not the drawing. It gathers the points of its trajectory for a graph on its panel, so its loop has two more
outputs and one more node reads them. Moved (mean): from 11.0 to 14.2; column changed: from 5.6 to 9.1 (mean) and from 11
to 18 (most).

The rows of `modbus_tcp.read_holding_registers` and `soak_bench.soak_bench` were written again on 2027-01-01, on the
decision of the owner (#1483): the blocks changed. A value read from `bytes` leaves on the second place, as the one of
`array.get`, and the blocks of the shipped libraries are 40 high, with their options below. `read_holding_registers`:
moved (mean) from 20.0 to 20.3; column changed from 0.7 to 0.8 (mean) and from 3 to 5 (most). `soak_bench`: moved (most)
from 43 to 44; its other figures are lower: moved (mean) from 22.8 to 21.5, column changed from 5.6 to 3.4 (mean) and from
16 to 11 (most).

The row of `settle` alone was written again on 2027-01-02, on the decision of the owner (#1468): the example itself
changed. `time.now` and `time.elapsed` take the error wire, which goes straight through both. Moved: from 4.0 to 4.1
(mean) and from 7 to 9 (most); column changed is equal.

The row of `first_bench` alone was written again on 2027-01-02, on the decision of the owner (#1513): the example itself
changed. `console.write_line` takes the error wire, after `file.append_text`. Moved (mean): from 6.6 to 8.0; column
changed: from 2.8 to 3.2 (mean) and from 6 to 5 (most); moved (most) is equal.

| Function | Nodes | Size | Zoom to fit | Wires probed | Moved | Column changed |
|---|---|---|---|---|---|---|
| `bench_selftest` | 2 | 422 × 164 | 100 % | 0 | – / 0 | – / 0 |
| `channel_voltage` | 1 | 398 × 440 | 100 % | 0 | – / 0 | – / 0 |
| `check_voltage` | 9 | 1078 × 408 | 100 % | 6 | 4.5 / 7 | 1.3 / 2 |
| `first_bench` | 16 | 1502 × 332 | 89 % | 5 | 8.0 / 14 | 3.2 / 5 |
| `projectile` | 25 | 1414 × 684 | 81 % | 19 | 14.2 / 22 | 9.1 / 18 |
| `read_voltage` | 4 | 550 × 188 | 100 % | 1 | 2.0 / 2 | 2.0 / 2 |
| `run_step` | 7 | 1102 × 228 | 100 % | 6 | 2.7 / 4 | 1.0 / 2 |
| `settle` | 11 | 1286 × 376 | 100 % | 7 | 4.1 / 9 | 1.4 / 5 |
| `station` | 17 | 1432 × 1360 | 41 % | 9 | 5.4 / 12 | 1.4 / 4 |
| `two_benches` | 23 | 1206 × 624 | 89 % | 12 | 8.4 / 14 | 3.2 / 5 |
| `wait_dut` | 12 | 1326 × 376 | 100 % | 10 | 6.5 / 9 | 3.2 / 8 |
| `dmm_driver.read_dc_volts` | 2 | 422 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
| `modbus_tcp.read_from` | 3 | 464 × 240 | 100 % | 0 | – / 0 | – / 0 |
| `modbus_tcp.read_holding_registers` | 40 | 3582 × 624 | 37 % | 35 | 20.3 / 40 | 0.8 / 5 |
| `psu.set_voltage` | 3 | 486 × 164 | 100 % | 2 | 1.5 / 2 | 0.0 / 0 |
| `relays.apply` | 2 | 414 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
| `soak.set_voltage` | 3 | 486 × 164 | 100 % | 2 | 1.5 / 2 | 0.0 / 0 |
| `soak.soak` | 14 | 1166 × 480 | 100 % | 8 | 6.4 / 13 | 4.8 / 9 |
| `soak.soak_test` | 10 | 1366 × 328 | 98 % | 1 | 10.0 / 10 | 2.0 / 2 |
| `soak_bench.soak_bench` | 46 | 3406 × 1464 | 38 % | 18 | 21.5 / 44 | 3.4 / 11 |
