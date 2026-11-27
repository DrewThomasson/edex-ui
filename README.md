<p align="center">
  <br>
  <img alt="Logo" src="media/logo.png">
  <br><br>
  <a href="https://github.com/DrewThomasson/edex-ui/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/release/DrewThomasson/edex-ui.svg?style=popout"></a>
  <a href="https://github.com/DrewThomasson/edex-ui/blob/master/LICENSE"><img alt="License" src="https://img.shields.io/github/license/DrewThomasson/edex-ui.svg?style=popout"></a>
  <br>
  <a href="https://github.com/DrewThomasson/edex-ui/releases/latest"><img alt="Download for macOS" src="https://badgen.net/badge/Download/macOS%20(Apple%20Silicon%20%2B%20Intel)/?color=grey&icon=apple&label"></a>
  <a href="https://github.com/DrewThomasson/edex-ui/releases/latest"><img alt="Download for Linux" src="https://badgen.net/badge/Download/Linux/?color=orange&icon=terminal&label"></a>
  <br><br>
</p>

# eDEX-UI, rewritten on Tauri

This fork rebuilds [eDEX-UI](https://github.com/GitSquared/edex-ui) (archived in 2021) on [Tauri](https://tauri.app) with a
native Rust backend. It looks and behaves like the original, but it's far lighter and runs natively on Apple Silicon.

eDEX-UI is a fullscreen, cross-platform terminal emulator and system monitor that looks and feels like a sci-fi computer interface.

### What changed (and what didn't)

**Same:** all of the UI. The original HTML/CSS, themes, fonts, sounds, keyboard layouts, boot sequence, globe and panel
code are reused, with edits only where they called Node.js or Electron. Existing settings, themes and keyboard layouts
are picked up from the same folder (`~/Library/Application Support/eDEX-UI` on macOS, `~/.config/eDEX-UI` on Linux).

**Different (under the hood):**

| | Original (Electron 12) | This version (Tauri) |
|---|---|---|
| Runtime | Bundled Chromium + Node (~100+ MB download) | System WebView + small Rust binary (~9 MB Linux package) |
| Apple Silicon | Intel build under Rosetta (or a patched arm64 Electron build) | Native arm64 and x64 builds |
| System stats | `systeminformation` in up to 7 worker processes, spawning `ps`, `lsof`, `netstat`, `sysctl` every few seconds | Read in-process with native OS APIs (`sysinfo` crate, `/proc`, `libproc`), cached |
| Terminal | node-pty + local WebSocket server on port 3000+ | Native PTY streamed over Tauri IPC channels (no open ports) |
| Terminal renderer | xterm.js 4 | xterm.js 6 (WebGL) |
| File browser | One IPC round trip per file (`lstat`) | One call per directory, native file watcher |

Small behavior notes:
- New installs default to your login shell (`$SHELL`, e.g. zsh on macOS) instead of `bash`.
- The update checker was removed (it pointed at the archived upstream repo).
- The `experimentalFeatures` setting (Chromium flags) has no effect.
- The ligatures add-on isn't included (the `chalkboard-ligatures` theme renders without ligatures).
- macOS and Linux are supported. Windows is untested.

The previous Electron-based Apple Silicon build of this fork is still available as release
[`v2.2.8-arm64-optimized`](https://github.com/DrewThomasson/edex-ui/releases/tag/v2.2.8-arm64-optimized).

---

<a href="https://youtu.be/BGeY1rK19zA">
  <img align="right" width="400" alt="Demo on YouTube" src="media/youtube-demo-teaser.gif">
</a>

Heavily inspired from the [TRON Legacy movie effects](https://web.archive.org/web/20170511000410/http://jtnimoy.com/blogs/projects/14881671) (especially the [Board Room sequence](https://gmunk.com/TRON-Board-Room)), the eDEX-UI project was originally meant to be *"[DEX-UI](https://github.com/seenaburns/dex-ui) with less « art » and more « distributable software »"*.

While keeping a futuristic look and feel, it strives to maintain a certain level of functionality and to be usable in real-life scenarios, with the larger goal of bringing science-fiction UXs to the mainstream.

<br>

## Features
- Fully featured terminal emulator with tabs, colors, mouse events, and support for `curses` and `curses`-like applications.
- Real-time system (CPU, RAM, swap, processes) and network (GeoIP, active connections, transfer rates) monitoring.
- Full support for touch-enabled displays, including an on-screen keyboard.
- Directory viewer that follows the CWD (current working directory) of the terminal.
- Advanced customization using themes, on-screen keyboard layouts, CSS injections. See the [wiki](https://github.com/GitSquared/edex-ui/wiki) for more info.
- Optional sound effects made by a talented sound designer for maximum hollywood hacking vibe.

## Screenshots
![Default screenshot](media/screenshot_default.png)

_[neofetch](https://github.com/dylanaraps/neofetch) on eDEX-UI 2.2 with the default "tron" theme & QWERTY keyboard_

![Blade screenshot](media/screenshot_blade.png)

_Checking out available themes in [eDEX's config dir](https://github.com/GitSquared/edex-ui/wiki/userData) with [`ranger`](https://github.com/ranger/ranger) on eDEX-UI 2.2 with the "blade" theme_

![Disrupted screenshot](media/screenshot_disrupted.png)

_[cmatrix](https://github.com/abishekvashok/cmatrix) on eDEX-UI 2.2 with the experimental "tron-disrupted" theme, and the user-contributed DVORAK keyboard_

![Horizon screenshot](media/screenshot_horizon.png)

_Editing eDEX-UI source code with `nvim` on eDEX-UI 2.2 with the custom [`horizon-full`](https://github.com/GitSquared/horizon-edex-theme) theme_

## Q&A
#### How do I get it?
Download the latest build for your system from the [Releases](https://github.com/DrewThomasson/edex-ui/releases/latest) page:
`*_aarch64.dmg` for Apple Silicon Macs, `*_x64.dmg` for Intel Macs, and `.AppImage`/`.deb`/`.rpm` for Linux.

The binaries are unsigned. On macOS, drag the app to Applications, then right-click it and choose **Open** the first
time (or run `xattr -cr /Applications/eDEX-UI.app`). On Linux, `chmod +x` the AppImage before running it.
#### I have a problem!
Search through the [Issues](https://github.com/GitSquared/edex-ui/issues) to see if yours has already been reported. If you're confident it hasn't been reported yet, feel free to open up a new one. If you see your issue and it's been closed, it probably means that the fix for it will ship in the next version, and you'll have to wait a bit.
#### Can you disable the keyboard/the filesystem display?
You can't disable them (yet) but you can hide them. See the `tron-notype` theme.
#### Why is the file browser saying that "Tracking Failed"? (Windows only)
On Linux and macOS, eDEX tracks where you're going in your terminal tab to display the content of the current folder on-screen.
Sadly, this is technically impossible to do on Windows right now, so the file browser reverts back to a "detached" mode. You can still use it to browse files & directories and click on files to input their path in the terminal.
#### Can this run on a Raspberry Pi / ARM device?
There are no prebuilt ARM Linux packages yet, but you can [build from source](#building-from-source) on the device (Tauri supports arm64 Linux).
#### Is this repo actively maintained?
The upstream project was archived in 2021 (see the [announcement](https://github.com/GitSquared/edex-ui/releases/tag/v2.2.8)). This fork keeps it running on modern systems.
#### How did you make this?
Glad you're interested! See [#272](https://github.com/GitSquared/edex-ui/issues/272).
#### This is so cool.
Thanks! If you feel like it, you can [follow me on Twitter](https://gaby.dev/twitter) to hear about new stuff I'm making.

<img width="220" src="https://78.media.tumblr.com/35d4ef4447e0112f776b629bffd99188/tumblr_mk4gf8zvyC1s567uwo1_500.gif" />


## Featured in...
- [Linux Uprising Blog](https://www.linuxuprising.com/2018/11/edex-ui-fully-functioning-sci-fi.html)
- [My post on r/unixporn](https://www.reddit.com/r/unixporn/comments/9ysbx7/oc_a_little_project_that_ive_been_working_on/)
- [Korben article (in french)](https://korben.info/une-interface-futuriste-pour-vos-ecrans-tactiles.html)
- [Hacker News](https://news.ycombinator.com/item?id=18509828)
- [This tweet that made me smile](https://twitter.com/mikemaccana/status/1065615451940667396)
- [BoingBoing article](https://boingboing.net/2018/11/23/simulacrum-sf.html) - Apparently i'm a "French hacker"
- [OReilly 4 short links](https://www.oreilly.com/ideas/four-short-links-23-november-2018)
- [Hackaday](https://hackaday.com/2018/11/23/look-like-a-movie-hacker/)
- [Developpez.com (another french link)](https://www.developpez.com/actu/234808/Une-application-de-bureau-ressemble-a-une-interface-d-ordinateur-de-science-fiction-inspiree-des-effets-du-film-TRON-Legacy/)
- [GitHub Blog's Release Radar November 2018](https://blog.github.com/2018-12-21-release-radar-november-2018/)
- [opensource.com Productive Tools for 2019](https://opensource.com/article/19/1/productivity-tool-edex-ui)
- [O'Reilly 4 short links (again)](https://www.oreilly.com/radar/four-short-links-7-july-2020/)
- [LinuxLinks](https://www.linuxlinks.com/linux-candy-edex-ui-sci-fi-computer-terminal-emulator-system-monitor/)
- [Linux For Everyone (Youtube)](https://www.youtube.com/watch?v=gbzqCAjm--g)
- [BestOfJS Rising Stars 2020](https://risingstars.js.org/2020/en#edex-ui)
- [The Geek Freaks (Youtube/German)](https://youtu.be/TSjMIeLG0Sk)
- [JSNation Open Source Awards 2021](https://osawards.com/javascript/#nominees) (Nominee - Fun Side Project of the Year)


## Building from source

Requirements: [Rust](https://rustup.rs) (stable) and Node.js 18+. On Linux you also need WebKitGTK:
`sudo apt install libwebkit2gtk-4.1-dev libsoup-3.0-dev librsvg2-dev libayatana-appindicator3-dev`.

```sh
npm install
npm run build        # app bundles end up in src-tauri/target/release/bundle/
npm run dev          # run in development mode
```

On a Mac, `./scripts/build-mac.sh` installs anything missing (Rust; Node via Homebrew), builds a native app and copies it
to `/Applications/eDEX-UI.app`.

Command-line flags work as before: `--nointro` skips the boot animation, `--nocursor` hides the mouse cursor.

Pushing a `v*` tag runs the [Release workflow](.github/workflows/release.yml), which builds macOS (Apple Silicon and Intel)
and Linux packages and attaches them to a GitHub release.

#### Project layout

- `ui/` – the frontend: the original eDEX-UI renderer, classes, CSS and assets, plus `shim.js`, a small compatibility layer
- `web-src/vendor.js` – bundles xterm.js, smoothie, howler and the Tauri APIs (`npm run build:vendor`)
- `src-tauri/src/` – the Rust backend: `pty.rs` (terminals), `stats.rs` (system info), `fsops.rs` (file browser),
  `net.rs` (ping, public IP, GeoIP), `config.rs` (settings files)

## Credits
eDEX-UI's source code was primarily written by me, [Squared](https://github.com/GitSquared). If you want to get in touch with me or find other projects I'm involved in, check out [my website](https://gaby.dev).

[PixelyIon](https://github.com/PixelyIon) helped me get started with Windows compatibility and offered some precious advice when I started to work on this project seriously.

[IceWolf](https://soundcloud.com/iamicewolf) composed the sound effects on v2.1.x and above. He makes really cool stuff, check out his music!

## Thanks
Of course, eDEX would never have existed if I hadn't stumbled upon the amazing work of [Seena](https://github.com/seenaburns) on [r/unixporn](https://reddit.com/r/unixporn).

This project uses a bunch of open-source libraries, frameworks and tools, including [Tauri](https://tauri.app) and the Rust [`sysinfo`](https://github.com/GuillaumeGomez/sysinfo) and [`portable-pty`](https://github.com/wezterm/wezterm/tree/main/pty) crates in this port.

I want to namely thank the developers behind [xterm.js](https://github.com/xtermjs/xterm.js), [systeminformation](https://github.com/sebhildebrandt/systeminformation) and [SmoothieCharts](https://github.com/joewalnes/smoothie).

Huge thanks to [Rob "Arscan" Scanlon](https://github.com/arscan) for making the fantastic [ENCOM Globe](https://github.com/arscan/encom-globe), also inspired by the TRON: Legacy movie, and distributing it freely. His work really puts the icing on the cake.

## Licensing

Licensed under the [GPLv3.0](LICENSE), like the original. eDEX-UI was created by [Squared](https://github.com/GitSquared);
this fork's Tauri port reuses its frontend code, themes, fonts, sounds and artwork.
