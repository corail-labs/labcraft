<!-- The title becomes the commit on main: a short English subject line. A pull request without a linked issue, or
that does what the issue puts out of scope, is closed without review (CONTRIBUTING.md); a fix of a few lines of prose
is the only exception. -->

Closes #

## What it changes

In a few lines, for someone who has not read the issue. Say what is not settled, if anything.

## What a user sees

<!-- One sentence for the release note, in the words of someone who uses LabCraft: "Right-click a constant to detach it
from its input, or to put it back." Write "Nothing." when nothing changes for them (a test, a document, a refactor). A
maintainer may reword it. -->

## How it was checked

The commands you ran and their output, the end of `cargo xtask ci` included; a picture or an SVG for a change that
shows. Say what you did not run.

```text
```

## Checklist

<!-- Keep the text of each box; a note can follow it. If you read GPL code of a system that LabCraft talks to, to learn how
it behaves (CONTRIBUTING.md, "Rules that aren't negotiable"), tick the box of the licences and write after it what you
read. -->

- [ ] It does what the issue asks and nothing it puts out of scope.
- [ ] `cargo xtask ci` passes on my machine (`cargo xtask setup` installs what it needs).
- [ ] An expected value in a test or a corpus was worked out by hand or from the documents, never from the output of
      the program.
- [ ] D-23: I did not run, script, inspect or screenshot LabVIEW for this change, nor read any of its files.
- [ ] No GPL, LGPL or AGPL code was read or copied for it, and no NI material and no detail of a real project is in it.
- [ ] `Changes the language:` is written below when a valid program becomes invalid or changes its meaning.

**AI tool used, if any** (optional; for example Codex, Claude Code, Cursor, Copilot): 
