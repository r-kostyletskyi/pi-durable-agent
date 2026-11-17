# Search tools

Gives Pi `grep`, `find` and `ls`: read-only search of files and folders, under the names and
parameters of the Pi CLI's own tools.

The core installs only `read`, `write`, `edit` and `bash`, and a subagent's tools are cut to its
parent's. A profile shared with the Pi CLI that says `tools: read, grep, find, ls` would lose three
of them here, and a read-only subagent could not search. With this extension on, that profile works
unchanged in both.

## Usage

| Tool   | Parameters                                                                       | Default limit |
| ------ | -------------------------------------------------------------------------------- | ------------- |
| `grep` | `pattern`, `path`, `glob`, `ignoreCase`, `literal`, `context`, `limit` (matches) | 100           |
| `find` | `pattern` (a glob), `path`, `limit` (results)                                    | 1000          |
| `ls`   | `path`, `limit` (entries)                                                        | 500           |

Paths are read against the conversation's folder. `grep` prints `path:line: text` for a match and
`path-line- text` for a context line; `find` prints paths relative to the search folder, with `/`
after a folder; `ls` sorts ignoring case, marks folders with `/` and includes dotfiles. Output is cut
at the limit, at 50 KB or at 2000 lines, and a bracketed notice says which, and what `limit` to try.

## Requirements

`grep` runs ripgrep (`rg`) and `find` runs `fd`, as Pi's tools do. Each is looked up as Pi does:
first in `<agent dir>/bin` (`~/.pi/agent/bin`, or `PI_CODING_AGENT_DIR`), where Pi puts the copies it
downloads, then in the absolute folders of the `PATH`. A relative `PATH` entry (`.`, `bin`) is
ignored, so a program inside the searched repository is never run, and only a regular, executable
file is accepted; the absolute path found is what runs. If none is found the tool returns an error
that says so (`grep needs ripgrep (rg): not found on PATH or in ~/.pi/agent/bin`); there is no slower
fallback. `ls` needs neither.

## Behavior

- Nothing is written. There is no configuration.
- The search runs in a child process, so a slow pattern or a huge tree does not block the server.
  `rg` uses a linear-time regex engine: `(a+)+$` is cheap. An aborted call settles at once; the
  child gets SIGTERM, and SIGKILL after 2 s if it is still there.
- The arguments are Pi's, with changes. Output is plain text (`--null --line-number
  --with-filename`) with `--max-columns=500 --max-columns-preview`, not `--json` as in Pi: `rg`
  cuts a long line itself, where `--json` prints it whole and this process would read and parse a
  150 MB minified line. `.git` and `node_modules` are excluded (`--hidden` would enter `.git`).
  `--no-require-git` is passed only outside a repository, so `.gitignore` applies there too, as it
  does for `find`. `grep` runs inside the search folder so a glob like `src/*.ts` is read against
  it. Context comes from `rg --context` instead of reading each file again. `.gitignore` is read as
  `git` reads it, including the folders above the search folder, and dotfiles are searched.
- Output is read as the child prints it and the child is killed at the limit, at 50 KB or at
  2000 lines, so a huge `limit` or `context` costs no more than the output it can return.
- When `rg` finds matches but cannot read some file, the result ends with a notice that carries
  the first line of its complaint.
- A path outside the conversation's folder is allowed, as in Pi: `~` is the home folder and a
  leading `@` is dropped. The tools only read, and `bash` reaches the same files.
- A path that is not a folder or file (a pipe, a socket, a device) is an error; no tool opens it.
  `ls` shows everything, `.git` and `node_modules` included.
- `rg` skips binary files and `grep` says `No matches found` for them; match lines are cut at 500
  characters. Results come in the order `rg` and `fd` print them, which is not sorted.

## Limits

- `grep` takes a Rust regular expression, as in Pi: no look-around and no back-references. A bad
  pattern returns `rg`'s own message.
- A `glob` follows `rg`'s `--glob`, so `!*.md` excludes; `find`'s pattern follows `fd --glob`.
- A `limit` below 1 is raised to 1 in all three tools; Pi's `find` and `ls` would return nothing.
- On Windows only `rg` and `fd` without an `.exe` suffix are found.
