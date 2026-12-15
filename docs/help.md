# Fidget help

## The modes

- **Classic** nudges the mouse a few pixels and back every so often.
- **Personified** moves it around in curves, with pauses, the way a person would.
- **Virtual** doesn't touch the mouse. It just tells the computer to stay awake. Some chat apps only look at mouse and keyboard input, so they might still show you as away.

Pick one from the menu, or in Settings > Modes.

## The icon

- **Off:** an empty pointer.
- **On:** a filled pointer with waves coming off the tip.
- **Paused:** a faded pointer with pause bars, while the screen is locked.

## Turning it on

- Click the icon and pick **Turn on**, or a length from **Keep on for**.
- Press the shortcut: Option-Command-J on a Mac, Ctrl+Alt+J elsewhere. You can change it in Settings.
- From a terminal: `fidget on --for 2h`, `fidget off`, `fidget status`. `fidget --help` has the rest.

## It isn't moving the mouse

- Classic and Personified only move once you've left the mouse alone for a bit. The first move comes after about 5 seconds; after that, Personified waits about 40 seconds between moves on Medium (90 on Calm, 15 on Busy).
- On a Mac, Fidget needs Accessibility access: System Settings > Privacy & Security > Accessibility, then switch Fidget on. The menu shows **Allow mouse movement…** until it has it.
- If Fidget is already switched on in that list and the menu still asks, the entry is for an older build. Switching it off and on doesn't help. Choose **Allow mouse movement…** in the menu: Fidget clears the old entry and asks again, and then you switch it on once more. `tccutil reset Accessibility com.antoinenz.fidget` in a terminal does the same.
- On Linux with Wayland, add yourself to the `input` group (`sudo usermod -aG input $USER`) and log back in.

If it still does nothing, check the log: Settings > About > **Show the log**. It notes each time a move stops and why.

## Sleep

Fidget only keeps the computer from falling asleep on its own. If you put it to sleep yourself, from the menu, the power button or by closing the lid, Fidget turns off and lets it sleep.

In Settings > Sleep and power you can also have it pause while the screen is locked, turn off on low battery, or turn back on after waking.

## Updates

Fidget checks for updates every few hours and puts **Update to…** in its menu when one is out. Until then the menu has **Check for updates…**. Settings > Updates checks when you open it, shows the version you have and has an **Update to…** button; Fidget restarts on the new version and opens that page again. On a Mac, if your account can't write to the Applications folder, macOS asks for an administrator (Touch ID works where the Mac allows it).

Installed from a `.deb`? Your package manager handles updates instead.

## First launch

- **Mac:** the app isn't signed by Apple yet. The first time, right-click Fidget in Applications and choose Open.
- **Windows:** if the icon isn't in the tray, click the little arrow by the clock and drag it out.
- **Linux on GNOME:** the tray needs the AppIndicator extension.

## Files

Settings and logs live in:

- Mac: `~/Library/Application Support/Fidget`
- Windows: `%APPDATA%\Fidget`
- Linux: `~/.config/fidget`

## Something wrong?

[Open an issue](https://github.com/Antoinenz/fidget/issues/new) and attach `fidget.log` if you can. Settings > About has **Report a problem** and **Show the log**. While the settings window is open on a Mac, the same links are in the Help menu at the top of the screen.
