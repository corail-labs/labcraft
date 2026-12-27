# Give it a panel and run it

The person who runs a bench does not look at the drawing: they have a panel, with fields to fill in and results to read. In
five minutes, you make one for `load_power`, the program of [Draw your first program](2-draw-your-first-program.md).

**1. Fill the panel.** In the drawing, right-click the dot of `voltage`, on the left edge of the frame, then click
`Add to the front panel`. Do the same for `current` and `limit`, then for `power` and `ok`, on the right edge. Each time, the
bar at the bottom of the window says what was added.

**2. Look at it.** Above the drawing, click the dial, `Panel`. `voltage`, `current` and `limit` are fields that a person fills
in, called controls. `power` is a value to read, and `ok` a light: these are indicators.

**3. Arrange it.** Drag an element to move it. Click one to select it, and `Inspector`, on the right, changes what it says and
its size.

**4. Run it as its user does.** In the menu `View`, click `Operator window`: the panel alone. Click the triangle at its top,
`Run`: `power` shows 18.0 W, and the light is on.

**5. Change a value.** Click the field `voltage`, type `24`, press Enter, and click `Run` again: 36.0 W, over the limit of 25 W,
and the light goes out.

A click on a control does two things: in the operator window, it changes the value; in the main window, it selects the control,
so that you change the panel.

**What next?** Open the examples from the start page: `soak_bench` watches a power supply on a panel with a chart, and
`check_voltage` shows how a program reads an instrument.
