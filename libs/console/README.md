# `console`: the text output of a program

*Status: built for release 0.5.0 (M4, [docs/io.md](../../docs/io.md), section 5): its declaration is `write_line.lcf`, its
crate `labcraft-console`.*

`console` lets a program write lines of text, to follow what it does while it runs: the value read from a board, the
step of a test, a frame sent. Its one function is native (`extern rust`, spec 4.1), and each host gives its own body,
so that the lines go where its user looks: the panel `Console` in the IDE, stderr for
`labcraft-cli run`, the stdout of a standalone executable, the console of the developer tools in the browser, and
always the report of the run (io.md 5, "The console").

```text
fn console.write_line(text: string, err: error = none) -> (err: error)
```

- `err` puts the lines in order: two calls joined by the error wire are written one after the other. It is `always`
  (spec 7.2): with an error on `err` the line is still written, and that error goes on.
- It never fails, so it makes no error of its own, and a call that is not given `err` can be written alone,
  `console.write_line(text)`, without a warning (spec 7.5). It needs no consent.
- The report keeps the lines in its field `console` ([commands.md](../../docs/commands.md) 7), each with its time on the
  clock of the run, within the bounds of the report: 10,000 lines at most, the rest counted in `more`.
- Reading a line typed by the human is not in 0.5.0.

## The bodies of the hosts

The crate holds the part every host shares: it keeps the lines for the report (a run going gives those so far to
`run.status`), and gives each one, as it is written, to the `Sink` that the host chose when it made `Console`.

| Host | Body |
|---|---|
| `labcraft-cli run` | A sink that writes each line to stderr, `--json` too; a `\n` in a text starts another line there, and on a terminal a tab stays a tab and every other control character shows as an escape (io.md 5, cli.md 4.1) |
| `labcraft-cli mcp` | No sink: stdout carries the protocol, so the lines are in the report, and `run.status` gives those so far |
| The IDE | No sink: the panel `Console` reads the field `console` of each `run.status` it asks for (ide.md 4) |
