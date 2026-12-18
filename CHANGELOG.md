# Changelog

## Unreleased

- On a Mac with iCloud Drive on, the desktop app's first start offers **Use iCloud Drive/Daybird**, a Daybird folder at the root of iCloud Drive, instead of Documents/Daybird. Windows, Linux and Macs without iCloud Drive still get Documents/Daybird. A folder you already chose stays where it is.
- **⌘↩** (**Ctrl+Enter** on Windows and Linux) presses the main button of the event popover and every dialog from any field in it, Notes included, where **Return** still adds a line. It checks the fields as a click does, never presses a destructive button such as **Delete** or **Empty Trash**, and the button's tooltip names the key.
- Every field, menu and checkbox has one finished look in light and dark. Menus such as **Repeat** and **Calendar** leave room for their arrow, checkboxes are the app's own box, filled with your accent colour and a tick when on, radio buttons take your accent colour, the event title shows one focus ring, **Notes** grows with what you type instead of showing a resize grip, the date and time fields fit without cutting off the year or AM/PM, and scrollbars inside panels match the theme.
- In search results and Agenda, **↑** and **↓** move through the list instead of moving the selected event, and deleting an event selects the next one.
- The Trash shows when each deleted event was, not only when it was deleted. The mini months label the days with two letters (Mo, Tu, We), and in Month a long title is cut short instead of the event's time.
- Right-click menus show each command's keys, such as **⌘C** for Copy. The Keyboard Shortcuts window says the arrow keys move an event only when one is selected.
- Settings has **Time format** (12-hour or 24-hour) and **Day starts at**, the hour Week and Day open at. **Time zone support** is now called **Show events in other time zones**.
- An empty week or day says how to add an event: press **N**, or drag in the grid.
- In the Trash and in search results, the toolbar says **Trash** or **Search** instead of the week, and **‹ Today ›** are off and say why. A command that's off, such as **Empty Trash…** with nothing in the Trash, says why in the command menu.
- The event popover's **Delete** is now quiet red text at the left, so it no longer looks as weighty as **Done**.
- **Press a Shortcut…** in the Keyboard Shortcuts window (**⌘/**) tells you what a key does: press it and the window names the command, or says there is none, without running it. **Esc** or **Stop** ends it, and so do 15 seconds without a key press.
- Keyboard focus follows what you have chosen. Tab onto an event to select it, and a selected event keeps focus after you move it with the keys, undo, or close its popover. **Return** on a focused event opens it. The mini month and the year take the arrow keys, and so do the choices in Settings and a calendar's colours. The focus ring is your accent colour, and a click no longer leaves the browser's outline behind.
- **A much smaller desktop app that uses less memory.** The Mac app is about 4 MB instead of 259 MB and takes less than half the memory, because it uses the system's web view instead of bringing its own browser. Your calendars, settings and window position carry over. On a Mac it needs macOS 15.4 or later. macOS may ask again whether Daybird may show notifications.
- On a Mac, choosing **Quit** from the Dock, logging out and shutting down wait for Daybird to save, as **⌘Q** does.
- In Safari, **Tab** reaches every button, checkbox and event, not only text fields, and a clicked button keeps the keyboard. **Backspace** with nothing selected no longer goes back a page and out of Daybird.
- **Esc** pressed the moment an event's popover or a window opens closes it. It was sometimes ignored.
- In Safari, the mini month's days line up with their weekdays, and both columns of the Keyboard Shortcuts window start at the same height.
- If you build Daybird yourself: `just install-desktop` offers to quit a running Daybird, installs, and opens it again.

## 1.1.0 - 2026-11-22

- The browser build opens a folder of calendars from your computer with **Open Calendar Folder…** (⌘O). Chrome and Edge save to it. Firefox and Safari open it read-only: you can look at, search and export it, and the commands that would change it are off and say why.
- A dialog whose fields are all off still takes the keyboard, so Escape closes it.

## 1.0.1 - 2026-11-17

- The ‹ Today › buttons in the toolbar stay put as the title changes width: the title keeps room for its longest form, and the buttons sit centred between it and the view buttons.

## 1.0.0 - 2026-11-17

The first release.

- The app shell: Day, Week, Month, Year and Agenda views with a toolbar to move through time, a sidebar with a mini month, the command menu (⌘K), the Keyboard Shortcuts window (⌘/), and Settings for appearance, accent colour, the first day of the week and week numbers.
- The desktop app for macOS, Windows and Linux, with a native menu bar.
- Daybird reads and writes `.ics` files itself. A file it hasn't changed is written back byte for byte, properties and components it doesn't know are kept, and a file it can't make sense of is refused with the line that went wrong.
- Time zones come from the system's own zone data, so every IANA zone works. Windows zone names in Outlook files are understood, a file's own VTIMEZONE is used when a name is unknown, and a VTIMEZONE is written for each zone a file needs.
- Repeating events follow every part of the iCalendar repeat rules, including extra and skipped dates, and a repeat is described in plain words such as "Every month on the last Friday".
- Events can be created, changed, moved between calendars and deleted, and a change to a repeating event can apply to one occurrence, to it and the ones after, or to all of them. Deleted events go to the Trash, and every change can be undone.
- Every change saves as soon as it's made, one file at a time, and a save that fails is retried and then offered again with Try Again. A calendar changed or deleted somewhere else while this window has unsaved changes opens a dialog to save a copy, keep this window's version or take the other one; nothing is overwritten without asking. Changes made elsewhere are picked up when the window comes to the front, and unsaved changes left by a closed window can be restored.
- Week and Day show events in a time grid: overlapping events side by side, all-day events in a strip on top, events past midnight in both days, and a line at the time now. Hours can be made taller or shorter.
- Month shows bars that wrap at week ends and a line for each timed event, as many as the window fits, with "N more" listing the rest of a day.
- The sidebar lists the calendars: show or hide each one on this device, add, rename, recolour and delete calendars, and pick the default calendar for new events, which every device opening the folder shares. A deleted calendar goes to the Trash for 30 days. The mini month marks days with events and shows the visible days as one rounded band, and the sidebar can be resized.
- Year tints each day by how busy it is and rings today. Agenda lists the events from a day on under day headings, loads 60 more days as it scrolls, and can show earlier days.
- Search (⌘F) finds events by title, place or notes, ignoring accents and case, and lists them nearest first; Return shows the first one.
- The Trash in the sidebar lists deleted events and calendars, which can be restored or deleted for good; calendars are kept for 30 days.
- Reminders: up to five per event from the popover, rung at their time in the status bar and as a system notification, once per device. A reminder missed while Daybird was closed rings on opening if it's less than an hour old.
- Import (⇧⌘I) adds the events of an `.ics` file to a calendar or a new one, skipping events already there. Export saves one calendar as an `.ics` file, and Export All saves every calendar in a zip.
- The desktop app keeps calendars in a folder you choose, Documents/Daybird by default, and Open Calendar Folder… switches to another. Saves are atomic and take turns with other programs saving the same file.
- In a browser without folder access, calendars are kept in the browser's own storage.
- The NAS server: `daybird-server --dir <folder>` serves the web app and one calendar folder, which every browser that opens it shares. Saves take turns with other programs as on the desktop, and a save over a change made elsewhere asks what to keep. A Docker image and a compose example are included; the server has no accounts and belongs behind a reverse proxy that asks for a login.
- Events are made by dragging on the grid, double-clicking, or ⌘N, and edited in a popover beside them that saves as you type; a whole visit to the popover undoes in one step, and Escape takes back a new event you haven't touched.
- Events move by dragging, in Month by days, and with the arrow keys; dragging an edge changes when one starts or ends, and Option-drag copies. Escape cancels a drag. Cut, copy, paste and duplicate work on the selected event, and right-clicking an event or empty grid opens a menu.
- The popover's Repeat menu makes an event repeat, and Custom… sets every few days, weeks, months or years, the weekdays, the day of the month or "the third Tuesday", the months, and an end date or count. A rule it can't show stays in words and can be replaced with a simple one.
- Time zone support in Settings adds a picker for the zone times show in, in Settings and the toolbar, and a Time zone field in the popover. Without it, an event in another zone shows its own time in the popover. Dragging or pasting an event in another zone keeps its zone.
- The `daybird` command line lists the events in a range, adds, changes and deletes events (one occurrence of a repeating event with `--occurrence`), lists the calendars, and imports and exports `.ics` files, with `--json` output. It saves against what it read, so it never overwrites a change made meanwhile by the app or another program.
- Opening an `.ics` file with the desktop app, from the Finder, the Explorer or the command line, asks which calendar to import it into.
- On a Mac, closing the window keeps Daybird in the Dock, and reminders keep ringing.
- Daybird has an app icon: a calendar page with a bird.
