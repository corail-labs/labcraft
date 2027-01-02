# Draw your first program

In ten minutes, you draw a program that multiplies a voltage by a current, and says whether the power stays under a limit.
You need no instrument, but [LabCraft installed](1-install-and-run-an-example.md): its web page does not run programs. On macOS,
press Cmd where this page says Ctrl.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../images/load_power-dark.svg">
  <img alt="The program that you draw: voltage and current enter a multiplication, whose result is the output power; a comparison of power with limit gives the output ok" src="../images/load_power-light.svg">
</picture>

**1. Make a project.** In the menu `File`, click `New project…` and choose an empty folder; if a project is open already, the
new one has its own window. Then, in `Project`, on the left, click `+`, then `New function…`, type `load_power` and press Enter.
An empty frame opens: your program.

**2. Give it three inputs.** In `Inspector`, on the right, click the field `Add input` (scroll down to it if it
does not show), type `voltage = 12 V` and press Enter.
A list opens on `f64[V]`, a number in volts: press Enter again. Do the same with `current = 1.5 A`, then `limit = 25 W`.

**3. Add the multiplication.** Right-click in the empty space, just to the right of the frame. Type `mul` and press Enter: `×`
appears, and the frame grows around it. Its two red `?` are inputs that wait for a wire.

**4. Draw two wires.** Press on the dot of `voltage`, just to the right of its square on the left edge of the frame, drag to the
upper input of `×`, and release. Do the same from `current` to the lower input. The square itself moves the input along the edge.

**5. Name the result.** Right-click the dot on the right of `×`, then click `Make an output of the function`. The output
`result` appears on the right edge: double-click its name, type `power` and press Enter. LabCraft found its unit, `W`: volts
times amperes are watts.

**6. Compare it with the limit.** Right-click below `×`, a little to its right, type `le` (less than or equal) and press Enter.
Draw a wire from the dot on the right of `×` to the upper input of `≤`, and one from `limit` to the lower input. Make an output
of its result, as in step 5, and name it `ok`. If a part of the drawing is out of sight, press Ctrl+0.

**7. Run it.** Press F5. In `Run`, at the bottom, you read:

```text
power = 18.0 W
ok = true
```

**Try this.** Double-click the `12 V` of `voltage`, type `24 V`, press Enter, then F5: the power is 36 W, and `ok` is false.
Ctrl+Z puts the 12 V back.

**If something is wrong**, `Problems`, at the bottom, says what, and a red outline shows where. Ctrl+Z takes back your last
step, as many times as you need. LabCraft writes each change as you make it: there is nothing to save. The file is text,
[load_power.lcf](load_power.lcf).

Next: [Give it a panel and run it](3-give-it-a-panel.md).
