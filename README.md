# rustbrowse

A tiny text-mode web browser with a built-in ad and tracker filter.

**378 KB as a single binary.** No web engine, no JavaScript, no dependencies.
It fetches a page, throws away the advertising and tracking blocks, and prints
what is left as readable text with numbered links you can follow from the
terminal.

Runs on **Linux, Windows and macOS**. It is plain Rust with no platform code:
the only thing it asks the system for is `curl`, which Linux and macOS always
have and Windows 10 and newer ship with.

## What it looks like

```console
$ rustbrowse https://news.ycombinator.com

------------------------------------------------------------------------
Hacker News
https://news.ycombinator.com/
------------------------------------------------------------------------

[1] Hacker News [2] new [3] | past [4] | comments [5] | ask [6] | show
1.
[11] Removing a fraud prevention test from Claude [12] (claude.com [13] )
64 points by matthieu_bl [14] 1 hour ago [15] | 31 comments [16]

1> 11
```

And on a page full of ads:

```console
$ rustbrowse --dump https://www.theguardian.com/

------------------------------------------------------------------------
Latest news, sport and opinion from the Guardian
https://www.theguardian.com/us
ad filter: 10 blocks removed
------------------------------------------------------------------------
```

## Install

Linux and macOS:

```sh
cargo build --release
install -Dm755 target/release/rustbrowse ~/.local/bin/rustbrowse
```

Windows (PowerShell):

```powershell
cargo build --release
copy target\release\rustbrowse.exe $env:USERPROFILE\bin\rustbrowse.exe
```

`curl` does the TLS; everything else is this program. Windows 10 1803 and newer
include `curl.exe`, so there is nothing to install.

The CI runs the build and the tests on all three systems on every push.

## Usage

```
rustbrowse [OPTIONS] <URL>

-d, --dump           Print the page once and exit
-b, --block <FILE>   Extra hosts to block, one per line
-h, --help           Print the help
-V, --version        Print the version
```

While reading a page:

| Key | What it does |
| --- | --- |
| a number | follow that link |
| `b` | back |
| `r` | reload |
| `q` | quit |
| any URL | go there |

## The ad filter

Two layers, both before anything is displayed:

1. **Hosts.** Requests to known ad and tracker hosts are refused outright, and
   subdomains are matched too, so `ads.doubleclick.net` is blocked by the
   `doubleclick.net` entry. Add your own with `--block hosts.txt`.
2. **Blocks.** Elements whose class or id is an advertising word (`ad`,
   `advert`, `sponsored`, `promo`, `banner`, `taboola`, `cookie`, `popup` and
   so on) are removed with their whole subtree, and the page tells you how many
   it dropped.

The matching is done on whole tokens, so `class="header"` and
`class="reader"` are kept: only real ad markers match.

## What it is not

- No CSS, no JavaScript, no images. It is a text browser, closer to `lynx` than
  to Firefox.
- One request per page: it does not fetch the sub-resources an ad would live in,
  so the host list matters for links you follow and for embedded hosts.
- The HTML reader is deliberately forgiving rather than correct: it never
  crashes on broken markup, and it will sometimes keep a line of navigation
  clutter that a real browser would hide.

It was written as an experiment: how much browser fits in a few hundred
kilobytes when you refuse to carry a rendering engine.

## Tests

```sh
cargo test
```

Eleven tests cover the HTML reader, the ad-block matching, URL resolution and
host parsing.

## License

MIT. See [LICENSE](LICENSE).
