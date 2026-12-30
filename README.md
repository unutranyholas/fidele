# Fidele

**For those who still read code.**

Agents write more and more of it, and someone still has to understand what is there. Fidele is a desktop app for reading a git checkout: a branch, file by file, at your own pace.

- **It remembers what you have read.** A line that stayed on screen counts as read, and stays read when the code moves to another file or a rebase rewrites it. An edited line is unread again.
- **Code, diffs and docs open in windows** side by side. Click a name in TypeScript to follow it to its definition or its usages, and threads show what was opened from where.
- **Comments on lines** go to your coding agent, and its answers come back to the same place.
- **Docs with live links to code**, and Mermaid diagrams, that tell when the code under them has changed.

It never changes your files or git's state: it only shows them. Nothing leaves your computer.

## Install

Take the file for your system from [Releases](https://github.com/unutranyholas/fidele/releases). You need [git](https://git-scm.com) too.

- **macOS 13 or later**: open the `.dmg` and drag Fidele to Applications. The app isn't notarized by Apple yet, so macOS refuses to open it the first time: allow it in System Settings → Privacy & Security → Open Anyway.
- **Windows**: unpack the `.zip` and start `fidele.exe`. The program isn't signed, so SmartScreen warns about it: More info → Run anyway.
- **Linux**: unpack the `.tar.gz` and start `./fidele`. It needs a Vulkan driver, on X11 or Wayland.

Fidele is made and used on a Mac. The versions for Windows and Linux are built and tested automatically, but nobody reads with them every day yet: [tell](https://github.com/unutranyholas/fidele/issues) what is wrong there.

## With an agent

The app is also a command line, `fide`. On a Mac, put it on your `PATH`:

```sh
ln -s /Applications/Fidele.app/Contents/Resources/fide.sh ~/.local/bin/fide
```

On Windows and Linux it lies beside the app. Then you or an agent can say what to show:

```sh
fide open .                      # a window on this repository
fide show src/app.ts:10-40       # these lines
fide show --branch new-menu      # what a branch changed
fide comments --wait             # wait for comments that have no answer yet
fide reply <id> "Fixed"          # answer one
```

`fide --help` has the rest. A plugin for Claude Code shows in Fidele what Claude does about your comments:

```
/plugin marketplace add unutranyholas/fidele
/plugin install fidele@fidele
```

## Where things are kept

- `.reading/` in the checkout: comments, docs and their snapshots. Git is told to ignore it.
- `.code-harness/` in your home folder: what you have read, and what was on screen.

## Build it

You need [Rust](https://rustup.rs), and `curl` and `tar`, which every system has.

```sh
cargo xtask typescript           # fetches TypeScript, once
cargo run --release -- /path/to/a/repository
```

`AGENTS.md` tells how the code is laid out, and how it is checked.

## License

[MIT](LICENSE). Fidele stands on [GPUI](https://www.gpui.rs) and [GPUI Kit](https://github.com/longbridge/gpui-kit), on TypeScript, and on Pele for diagrams. Its fonts are Inter and JetBrains Mono, and the icons of files are from Trees by Pierre. Their licences go with the app.
