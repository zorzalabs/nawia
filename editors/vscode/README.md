# Nawia for VS Code

[Nawia](https://github.com/zorzalabs/nawia) is a small, statically typed programming language with error messages that teach. This extension brings them into the editor, while you type.

You can also [try Nawia in the browser](https://zorzalabs.github.io/nawia/) first, with nothing to install.

## What it does

**Messages while you type.** The whole message, as the compiler prints it: what is wrong, the other places it talks about, and a `help:` line that says what to do.

![A message on a misspelled method, with a help line that names the right one](images/messages.png)

**Quick fixes.** If a suggestion says exactly what to change, one click changes it.

![The quick fix "Change to length"](images/quick-fix.png)

**Types on hover.** Point at a name to see its type and its documentation. Go to definition takes you to where it is declared.

![Hover on a call shows the function and its documentation](images/hover.png)

**Completions.** After a dot you get the fields, the methods, and every function that takes the value as its first parameter, because `x.f(y)` is another way to write `f(x, y)`.

![After a dot: two fields, a method, and a function of the program](images/completions.png)

**Tidy on save.** Saving a file gives it the one layout that all Nawia code has, the same as `nawia fmt`.

**Colours** for `.nwa` files, with the code inside of strings, and an outline of each file.

## What you need

The `nawia` program. On macOS and Linux, this gets it:

```sh
curl -fsSL https://zorzalabs.github.io/nawia/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://zorzalabs.github.io/nawia/install.ps1 | iex
```

There are [other ways](https://github.com/zorzalabs/nawia#install) too. The extension looks for `nawia` where a terminal finds it, and then where these scripts and `cargo install` put it. If yours is somewhere else, say so in the setting `nawia.path`.

Without `nawia` you still get the colours, and a message that says what is missing.

## Settings

| Setting | What it does |
| --- | --- |
| `nawia.path` | Where the `nawia` program is. Empty means: find it. |
| `nawia.trace.server` | Writes what the editor and `nawia` say to each other to the output panel. Useful for a bug report. |

Files are tidied when you save them. To turn that off, add this to your settings:

```json
"[nawia]": { "editor.formatOnSave": false }
```

## Commands

- **Nawia: Restart the Language Server**, for after you installed a new `nawia`.

## Something is wrong?

Please [open an issue](https://github.com/zorzalabs/nawia/issues). The output panel has a channel called Nawia that shows what happened.
