# Figures after the blocks of visa, scpi, string and errors

Written once by the code of #535 (the blocks of `visa` and `scpi` 40 × 32 with their options on the bottom side, the
blocks of `string` and `errors`, a variadic call that grows by one place per value, and `below` rounded up to the grid;
notation 3.2): `cargo xtask figures`, on 2026-12-06, on the decision of the owner. Those sizes change the figures of
stability by design. Moved (mean): `wait_dut` from 5.8 to 6.5, `two_benches` from 8.3 to 8.4; better: `projectile`
from 11.7 to 11.5, `station` from 5.8 to 5.4; the others equal; `first_bench` (0.5.0) is new in the table. They replace
`m1-straight.md` as the threshold of scenario 5 of `docs/acceptance-m1.md`, point 2: `cargo xtask figures --against
tests/figures/m1-blocks-535.md` fails when a figure of stability of an example is worse now. Never written again from
the code under test.

| Function | Nodes | Size | Zoom to fit | Wires probed | Moved | Column changed |
|---|---|---|---|---|---|---|
| `bench_selftest` | 2 | 422 × 164 | 100 % | 0 | – / 0 | – / 0 |
| `channel_voltage` | 1 | 406 × 440 | 100 % | 0 | – / 0 | – / 0 |
| `check_voltage` | 9 | 1054 × 408 | 100 % | 6 | 4.5 / 7 | 1.3 / 2 |
| `first_bench` | 16 | 1728 × 408 | 77 % | 5 | 6.4 / 14 | 2.8 / 6 |
| `projectile` | 24 | 1302 × 640 | 87 % | 17 | 11.5 / 22 | 5.6 / 11 |
| `read_voltage` | 4 | 518 × 188 | 100 % | 1 | 2.0 / 2 | 2.0 / 2 |
| `run_step` | 7 | 1102 × 268 | 100 % | 6 | 2.5 / 4 | 1.0 / 2 |
| `settle` | 11 | 1054 × 376 | 100 % | 7 | 4.0 / 7 | 1.4 / 5 |
| `station` | 17 | 1408 × 1360 | 41 % | 9 | 5.4 / 12 | 1.4 / 4 |
| `two_benches` | 23 | 1190 × 672 | 83 % | 12 | 8.4 / 14 | 3.2 / 5 |
| `wait_dut` | 12 | 1222 × 376 | 100 % | 10 | 6.5 / 9 | 3.2 / 8 |
| `dmm_driver.read_dc_volts` | 2 | 406 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
| `modbus_tcp.read_from` | 3 | 464 × 236 | 100 % | 0 | – / 0 | – / 0 |
| `modbus_tcp.read_holding_registers` | 40 | 3064 × 632 | 43 % | 35 | 20.1 / 39 | 0.7 / 3 |
| `psu.set_voltage` | 3 | 462 × 164 | 100 % | 2 | 1.5 / 2 | 0.0 / 0 |
| `relays.apply` | 2 | 390 × 164 | 100 % | 1 | 1.0 / 1 | 0.0 / 0 |
