## Uplinx 2.4.1

**AmneziaWG obfuscation built in**
- Configs with AmneziaWG obfuscation (AWG 1.0, 1.5 and 2.0: S1–S4, H1–H4 ranges, I1–I5 packets) now connect without the official AmneziaWG client and without administrator rights, on Windows and Linux.
- The engine (mihomo) is downloaded once, the first time you connect to such a server, and runs hidden in the background.
- Proxy mode, TUN mode, routing rules and presets work for these servers like for any other.
- Names are resolved inside the tunnel with the DNS from the config, so nothing leaks past the VPN.
- If the tunnel stops, the kill switch and automatic reconnect work as usual.

**Downloads**
- `Uplinx-2.4.1.msi`: installs for the current user, no admin rights needed.
- `Uplinx-2.4.1-portable-win64.zip`: unpack anywhere and run `Uplinx.exe`.
- `Uplinx-2.4.1-win64.exe`: the bare program (used by the in-app updater).
- `uplinx-2.4.1-1-x86_64.pkg.tar.zst`: Arch Linux package.
- `uplinx-2.4.1-linux-x86_64`: the bare Linux program.
- `SHA256SUMS.txt`: checksums.

## Uplinx 2.4.0

**Updates replace the program in place**
- "Update now" downloads only the new program file, checks it against the release checksums, swaps it for the running one and restarts Uplinx in a couple of seconds. Nothing is uninstalled, no installer window appears, settings, shortcuts and taskbar pins stay.
- A damaged or tampered download is refused instead of being installed.
- Updating from 2.3.x still goes through the installer one last time; from 2.4.0 on every update is in place.

**Uplinx for Linux (Arch)**
- An Arch Linux package: install it with `sudo pacman -U uplinx-2.4.0-1-x86_64.pkg.tar.zst`. Works on X11 and Wayland.
- System proxy mode sets the GNOME and KDE proxy settings and puts the old ones back on disconnect.
- TUN mode asks for your password once to give the Xray and sing-box cores the network admin permission; no need to run Uplinx as root.
- Tray icon with the same menu as on Windows (GNOME needs the AppIndicator extension; without a tray, closing the window minimises it), notifications, autostart, `uplinx://` links, system accent colour and dark mode.
- In-app updates go through pacman, so the package database stays correct.

**Signed builds**
- The release workflow signs `Uplinx.exe` and the installer as soon as a code-signing certificate is added to the repository secrets.

## Uplinx 2.3.3

**Updates install over the old version**
- An update now installs on top of the version you have instead of removing it first: shortcuts and taskbar pins stay, and if an update fails the old version keeps working.
- The installer closes a running Uplinx before replacing it, so its files are never left half-updated.

**Layout checked screen by screen**
- Every screen, widget, dialog and connection state was rendered at the smallest window size in English and Russian, and everything that was cut off or crowded was fixed:
- The Connect widget keeps its padding while connecting; long statuses wrap instead of being cut.
- Small widgets drop their title before it turns into "…", and their numbers get smaller (Speed stacks its two values) instead of being cut.
- Widgets have minimum sizes their content really fits in; older layouts are adjusted automatically.
- In edit mode the remove and resize buttons sit on the widget corners, clear of the title.
- Unselected options in dialogs and on the first-start notice are visible again.
- In a narrow window the Servers screen keeps all its buttons (the secondary ones show icons) and the sort row scrolls sideways.
- The shapes on empty screens animate again.

## Uplinx 2.3.2

**Uplinx always opens**
- Starting Uplinx while an earlier copy is stuck in the background (for example one left over after installing an update) used to do nothing: the new start handed over to the stuck copy and quit. Now the running copy has to confirm it showed its window; if it doesn't, the stuck copy is closed and Uplinx starts normally.
- A window brought back by a second start or a link now updates right away.

## Uplinx 2.3.1

**Subscriptions that only serve some apps**
- Uplinx now presents itself as Happ first, then INCY, and only then as other clients. Services that refuse v2rayN used to send you an "app not supported" message for each refused try; now the first try usually works. A User-Agent you typed yourself, or the client that already worked for a subscription, still goes first.
- A reply full of placeholder addresses (like `avtofic31` instead of a real domain) is recognised as a refusal, and Uplinx tries the next client instead of saving servers nobody can reach.
- Servers with such an address show "bad address" at once instead of waiting for a ping timeout.

## Uplinx 2.3

**Home widgets, reworked**
- Dragging a widget follows the pointer exactly — no more jitter — and a tinted cell shows where it will land. On release it springs into place while the others glide out of the way.
- Moving or resizing one widget no longer makes the whole dashboard flash and reappear.
- Arranging widgets no longer scrolls the page by accident.
- Every widget has a minimum size its content fits in; layouts saved by older versions are repaired automatically.
- Removing a widget closes the gap it leaves, and both removing and "Reset" can be undone. A newly added widget scrolls into view.

**Motion and design (Material 3 Expressive)**
- One scale for corners, spacing, sizes and motion across the whole app.
- Buttons, chips, segments, switches and list rows respond to every press with a small spring; the navigation indicator grows out of its icon.
- Connecting sends a ring out of the button; the status dot breathes while connecting; ping is measured with waving dots; charts, progress bars and menus move smoothly; text fields float their labels.

**Fixes**
- Switches always show the real setting (a rule's switch could stay put when the rule was moved).
- Settings fields return to the saved value when an entry is rejected; SOCKS and HTTP can't share a port; the ping URL must be http(s).
- Server search and log filters are kept when you leave the screen and come back.
- Messages show above open dialogs, so a failed import inside the "Add servers" dialog tells you why.
- Undo after deleting a server or subscription restores just that — nothing else that changed meanwhile.
- Pasting a link you already have doesn't add a second copy.
- A second press on "Connecting…" cancels the core download; slow connections no longer cut the download off after 60 seconds.
- A Direct DNS given as a hostname (DoH), IPv6 or with a port no longer stops Xray from starting; sing-box reads IPv6 DNS addresses correctly.

## Also new since 2.1

**sing-box engine**
- Choose Xray or sing-box in Settings → Core. sing-box is downloaded when you pick it and runs the same servers, modes, rules and split tunnelling.
- Servers sing-box can't run (xhttp, Xray JSON, AmneziaWG) automatically use Xray, and if sing-box ever refuses a config, Xray takes over — you are never left offline.

**Servers**
- Measure the real download speed of every server in one go; each server shows its speed, and you can sort by it.
- "Countries": servers grouped by country with flags and the best ping of each group.

**Routing**
- Ready-made rule sets: streaming, AI services and social networks through the VPN, games directly, block torrents.
- Programs: pick running apps — with their icons — and send them through the VPN, directly or block them. Icons also show in rules and split tunnelling.
- A rule that names a category missing from your geo databases is skipped instead of stopping the core.

**Home**
- Speedometer widget: a live dial for the running test or your current download speed.

**Look & feel**
- A short notice on first start: author, MIT licence and terms of use, with a language choice.

