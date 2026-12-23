# Changelog

## 2.0.0 - 2026-12-22

### Before you update

- **The Mac app now needs macOS 15.4 or later.** It was macOS 13. On an older macOS, stay on Daybird 1.1.0.
- **On Windows, uninstall the old version before you install this one.** The new installer doesn't replace it, so you would end up with two copies of Daybird. Uninstalling the old one keeps your settings and files.
- **macOS may ask about notifications again.** If it does, allow them to keep getting reminders from Daybird.
- **On Linux, the AppImage needs Ubuntu 22.04 or a system at least as new.**
- If you build the desktop app yourself, you now need [Rust](https://rustup.rs) 1.94 or newer and [what Tauri needs on your system](https://tauri.app/start/prerequisites/).

### What's new

- **Find out what a key does.** Choose **Press a Shortcut…** in the Keyboard Shortcuts window (**⌘/**, or **Ctrl+/** on Windows and Linux) and press any key: the window names its command, or says there is none, without running it. **Esc** or **Stop** ends it, and so do 15 seconds without a key press.
- **Choose how times are shown.** Settings has **Time format** (12-hour or 24-hour) and **Day starts at**, the hour Week and Day open at. **Time zone support** is now called **Show events in other time zones**.
- **Press the main button from any field.** **⌘↩** (**Ctrl+Enter** on Windows and Linux) presses the main button of the event popover and every dialog from any field in it, Notes included, where **Return** still adds a line. It checks the fields as a click does and never presses a destructive button such as **Delete** or **Empty Trash**. The button's tooltip names the key.
- **Move through lists with the arrow keys.** In search results and Agenda, **↑** and **↓** go through the list instead of moving the selected event, and deleting an event selects the next one.

### Improvements

- **A much smaller desktop app that uses less memory.** The Mac app is about 4 MB instead of 259 MB and takes less than half the memory, because it uses the system's web view instead of bringing its own browser. Your calendars, settings and window position carry over.
- **New calendars can go in iCloud Drive.** On a Mac with iCloud Drive on, the desktop app's first start offers **Use iCloud Drive/Daybird**, a Daybird folder at the root of iCloud Drive, instead of Documents/Daybird. Windows, Linux and Macs without iCloud Drive still get Documents/Daybird. A folder you already chose stays where it is.
- **Keyboard focus follows what you have chosen.** Tab onto an event to select it, and a selected event keeps focus after you move it with the keys, undo, or close its popover. **Return** on a focused event opens it. The mini month and the year take the arrow keys, and so do the choices in Settings and a calendar's colours. The focus ring is your accent colour, and a click no longer leaves the browser's outline behind.
- **Fields, menus and checkboxes match in light and dark.** Menus such as **Repeat** and **Calendar** leave room for their arrow, and checkboxes and radio buttons take your accent colour. The event title shows one focus ring, **Notes** grows with what you type, the date and time fields fit without cutting off the year or AM/PM, and scrollbars inside panels match the theme.
- **Right-click menus show each command's keys**, such as **⌘C** for Copy. The Keyboard Shortcuts window now says the arrow keys move an event only when one is selected.
- **Empty weeks and days say how to add an event.** Press **N**, or drag in the grid.
- **Commands that are off say why.** In the Trash and in search results, the toolbar says **Trash** or **Search** instead of the week, and **‹ Today ›** are off and give the reason. The command menu does the same for a command such as **Empty Trash…** when the Trash is empty.
- **The Trash shows when each deleted event was**, as well as when it was deleted.
- **Months are easier to read.** The mini months label the days with two letters (Mo, Tu, We), and in Month a long title is cut short instead of the event's time.
- **A quieter Delete in the event popover.** It is now red text at the left, so it no longer looks as weighty as **Done**.
- **If you build Daybird yourself**, `just install-desktop` offers to quit a running Daybird, installs, and opens it again.

### Bugs fixed

- **Esc** pressed the moment an event's popover or a window opens now closes it. It was sometimes ignored.
- In Safari, **Tab** reaches every button, checkbox and event as well as text fields, and a clicked button keeps the keyboard.
- In Safari, **Backspace** with nothing selected no longer goes back a page and out of Daybird.
- In Safari, the mini month's days line up with their weekdays, and both columns of the Keyboard Shortcuts window start at the same height.

## 1.1.0 - 2026-11-22

### What's new

- **Open a calendar folder in the browser.** **Open Calendar Folder…** (⌘O, Ctrl+O) now works in the browser too, so you can use the same folder of `.ics` files as the desktop app. In Chrome and Edge, Daybird saves your changes to the folder. Firefox and Safari can only give Daybird a copy of the folder's files, so there it opens read-only: you can look at, search and export every calendar, and the commands that would change one are greyed out, with the reason on hover. The browser doesn't keep access to the folder, so you pick it again on your next visit.

## 1.0.1 - 2026-11-17

### Improvements

- **The ‹ Today › buttons stay put.** They used to shift sideways as the title above the calendar changed width ("May 2026" to "September 2026", say). The title now keeps room for its longest form, and the buttons sit centred between it and the view buttons, so you can keep clicking in one place.

## 1.0.0 - 2026-11-17

The first release of Daybird, a calendar you can run almost entirely from the keyboard, on Linux, macOS or Windows. Each calendar is a plain `.ics` file in a folder you choose.

### What's new

- **Five views.** Day, Week, Month, Year and Agenda, one key each (**D**, **W**, **M**, **Y**, **A**), with **J** and **K** to move through time and **T** for today.
- **Every command from the keyboard.** Press **Ctrl+K** (**⌘K** on a Mac) to run any command by name, and **Ctrl+/** (**⌘/**) to see every shortcut.
- **Make and change events your way.** Drag on the grid, double-click, or press **N**. Edit in a popover that saves as you type. Move events by dragging or with the arrow keys, drag an edge to change the length, and hold Option (Alt on Windows and Linux) as you drag to copy.
- **Repeating events.** Every day, week, month or year, on chosen weekdays, "the third Tuesday" or "the last Friday", until a date or a number of times. A change can apply to one occurrence, to it and the ones after, or to all of them.
- **Your files, not a database.** Daybird reads and writes standard iCalendar files that any other calendar app can open, and keeps everything in them it doesn't understand. A file it hasn't changed is written back byte for byte.
- **Nothing is overwritten without asking.** Every change saves at once. If a calendar was changed somewhere else meanwhile, a dialog lets you keep yours, take theirs, or save yours as a copy. Every change to an event can be undone, and deleted events and calendars stay in the **Trash** for 30 days.
- **Time zones.** Turn on time zone support in **Settings** to show times in any zone and give each event its own.
- **Reminders.** Give an event up to five. They show in the status bar and as a system notification while Daybird is open, and on a Mac they keep ringing after you close the window.
- **Search.** **Ctrl+F** (**⌘F**) finds events by title, place or notes.
- **Import and export.** Bring events in from another calendar app's `.ics` file, and save one calendar as an `.ics` file or all of them as a `.zip`. Opening an `.ics` file with Daybird, from the file manager or the command line, asks which calendar to add it to.
- **Run it on a NAS.** A Docker image, built from the source, serves one calendar folder to every browser that opens it. It has no accounts, so put it behind a reverse proxy that asks for a login.
- **The `daybird` command line.** List, add, change and delete events from a terminal or a script, with JSON output.
