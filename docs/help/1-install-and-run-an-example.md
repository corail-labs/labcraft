# Install and run an example

LabCraft is a language that you draw: boxes compute, and wires carry the values between them. In five minutes you install
it, open an example and read its result. You need no instrument.

**1. Install it.** Download LabCraft from its [releases page](https://github.com/corail-labs/labcraft/releases).

- **Windows**: open a file that ends in `.msi`; the two are the same. LabCraft is not signed yet, so Windows may say "Windows
  protected your PC": choose *More info*, then *Run anyway*, then *Yes*. Then open LabCraft from the Start menu. Without the
  rights of an administrator, take the file that ends in `windows-x64.zip`, unzip it and open `labcraft`.
- **macOS**: take the file that ends in `macos-arm64.tar.gz` for Apple Silicon, or in `macos-x64.tar.gz` for Intel, and unpack
  it. Open a terminal in its folder, type `xattr -d com.apple.quarantine labcraft labcraft-cli`, then open `labcraft`. Where
  these pages say Ctrl, press Cmd.
- **Linux**: take the file that ends in `linux-x64.tar.gz`, unpack it and open `labcraft`.

**2. Open the examples.** On the start page, click `The examples`. LabCraft copies them into your documents, in the folder
`LabCraft`, and opens the first one, `projectile`: the flight of a ball thrown at 45°.

**3. Look around.** The drawing in the middle is the program. The values enter on its left edge and the results leave on its
right edge. The big box is a loop: it moves the ball a hundredth of a second at a time, until it is back on the ground. To
read the small texts, turn the wheel of the mouse with Ctrl held; Ctrl+0 shows the whole drawing again.

**4. Run it.** Press F5. `Run` comes to the front at the bottom of the window, and says `Ended`, then the results:
`flight_time`, about 4.1 s, `range`, how far the ball went, about 82 m, and `apex`, how high, about 20 m.

**5. See the flight.** In the menu `View`, click `Operator window`: the program without its drawing, as the person who uses it
sees it. Click the triangle at its top, `Run`, and the graph draws the flight; make the window larger to see all of it. Then
click the field `vx0`, the speed forward, type `30`, press Enter and click `Run` again: `range` says 122.70 m.

**The other examples** are in `Project`, on the left of the main window. Double-click `check_voltage` and press F5: it reads a
multimeter that LabCraft simulates.

**The copy is yours**: change what you like, LabCraft never writes over it. To start again from a new one, close LabCraft, rename
or delete the folder of the copy, open LabCraft again and click `The examples`.

Next: [Draw your first program](2-draw-your-first-program.md).
