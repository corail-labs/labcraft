# Figures after the blocks of array, time, file and console

Written once by the code of #740 (the blocks of `array`, `time`, `file` and `console`, those of `file` and `console` 32
high and no longer 40, and the unit of `with_unit` and `unitless` with an arrow and no brackets, `→V` 24 wide and no
longer 32; notation 3.2): `cargo xtask figures`, on 2026-12-16, on the decision of the owner. Those sizes change the
figures of stability by design. Moved (mean): `first_bench` from 6.4 to 6.6; the others equal; the functions of `soak`
(0.6.0) and `soak_bench` (0.7.0) are new in the table. They replace `m1-blocks-535.md` as the threshold of scenario 5 of
`docs/acceptance-m1.md`, point 2: `cargo xtask figures --against tests/figures/m1-blocks-740.md` fails when a figure of
stability of an example is worse now. Never written again from the code under test.

| Function | Nodes | Size | Zoom to fit | Wires probed | Moved | Column changed |
|---|---|---|---|---|---|---|
| `bench_selftest` | 2 | 422 × 164 | 100 % | 0 | – / 0 | – / 0 |
| `channel_voltage` | 1 | 406 × 440 | 100 % | 0 | – / 0 | – / 0 |
| `check_voltage` | 9 | 1054 × 408 | 100 % | 6 | 4.5 / 7 | 1.3 / 2 |
| `first_bench` | 16 | 1728 × 392 | 77 % | 5 | 6.6 / 14 | 2.8 / 6 |
| `projectile` | 24 | 1302 × 640 | 87 % | 17 | 11.5 / 22 | 5.6 / 11 |
| `read_voltage` | 4 | 518 × 188 | 100 % | 1 | 2.0 / 2 | 2.0 / 2 |
| `run_step` | 7 | 1102 × 268 | 100 % | 6 | 2.5 / 4 | 1.0 / 2 |
| `settle` | 11 | 1054 × 376 | 100 % | 7 | 4.0 / 7 | 1.4 / 5 |
| `station` | 17 | 1408 × 1360 | 41 % | 9 | 5.4 / 12 | 1.4 / 4 |
| `two_benches` | 23 | 1190 × 672 | 83 % | 12 | 8.4 / 14 | 3.2 / 5 |
| `wait_dut` | 12 | 1222 × 376 | 100 % | 10 | 6.5 / 9 | 3.2 / 8 |
| `dmm_driver.read_dc_volts` | 2 | 398 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
| `modbus_tcp.read_from` | 3 | 464 × 236 | 100 % | 0 | – / 0 | – / 0 |
| `modbus_tcp.read_holding_registers` | 40 | 3064 × 632 | 43 % | 35 | 20.1 / 39 | 0.7 / 3 |
| `psu.set_voltage` | 3 | 454 × 164 | 100 % | 2 | 1.5 / 2 | 0.0 / 0 |
| `relays.apply` | 2 | 390 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
| `soak.set_voltage` | 3 | 454 × 164 | 100 % | 2 | 1.5 / 2 | 0.0 / 0 |
| `soak.soak` | 14 | 1126 × 528 | 100 % | 8 | 5.4 / 13 | 4.8 / 9 |
| `soak.soak_test` | 10 | 1374 × 336 | 97 % | 1 | 10.0 / 10 | 2.0 / 2 |
| `soak_bench.soak_bench` | 46 | 3510 × 1544 | 36 % | 18 | 21.4 / 45 | 5.6 / 16 |
