// Desktop checks: the built app runs headless (no window, Dock icon, notification or system dialog) on throwaway
// profiles and calendars. `just e2e-desktop` builds it first. The throwaway profile matters: the app must never read
// the owner's settings or calendars. What the page itself does is covered by the `web` and `webkit` projects.
import {
  chmodSync,
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { DesktopApp, removePageStorage } from './desktopApp.ts';
import { expect, test } from './fixtures.ts';

const BASIC = fileURLToPath(new URL('./fixtures/basic', import.meta.url));
const OLD_PROFILE = fileURLToPath(new URL('./fixtures/electron-profile', import.meta.url));
const MAC = process.platform === 'darwin';

const stamp = (time: number) => new Date(time).toISOString().replace(/[-:]|\.\d+/g, '');

/** A calendar file with one hour-long event from `start`, with a reminder at its start if asked. */
function calendar(title: string, start: number, reminder = false): string {
  const alarm = ['BEGIN:VALARM', 'ACTION:DISPLAY', `DESCRIPTION:${title}`, 'TRIGGER:PT0S', 'END:VALARM'];
  return [
    'BEGIN:VCALENDAR',
    'VERSION:2.0',
    'PRODID:-//Elsewhere//EN',
    'BEGIN:VEVENT',
    `UID:${title.replace(/\W/g, '-')}@elsewhere.test`,
    'DTSTAMP:20261110T100000Z',
    `DTSTART:${stamp(start)}`,
    `DTEND:${stamp(start + 3_600_000)}`,
    `SUMMARY:${title}`,
    'LOCATION:Room 4',
    ...(reminder ? alarm : []),
    'END:VEVENT',
    'END:VCALENDAR',
    '',
  ].join('\r\n');
}

test.describe('Desktop, browser and NAS', () => {
  let temp: string;
  let folder: string;
  let app: DesktopApp;
  let running: DesktopApp[];

  /** Starts the app headless on the test's own profile and calendar folder. */
  function launch(args: readonly string[] = [], extra: NodeJS.ProcessEnv = {}): DesktopApp {
    const env = {
      ...process.env,
      DAYBIRD_HEADLESS: '1',
      DAYBIRD_USER_DATA: path.join(temp, 'profile'),
      DAYBIRD_DOCUMENTS: path.join(temp, 'Documents'),
      DAYBIRD_FOLDER: folder,
      ...extra,
    };
    const started = new DesktopApp(env, args);
    running.push(started);
    return started;
  }

  const text = (selector: string) =>
    app.evaluate((s) => document.querySelector(s)?.textContent ?? null, selector);
  const label = (selector: string) =>
    app.evaluate((s) => document.querySelector(s)?.getAttribute('aria-label') ?? null, selector);
  /** The open dialog's title, or null. */
  const dialogTitle = () =>
    app.evaluate(() => {
      const id = document.querySelector('[role=dialog]')?.getAttribute('aria-labelledby');
      return (id && document.getElementById(id)?.textContent) || null;
    });
  const expectDialog = (title: string | null) => expect.poll(dialogTitle).toBe(title);
  const expectView = (name: string) => expect.poll(() => label('[role=main], main')).toBe(name);
  /** Waits for the open folder's name in the status bar: before that, only the app's own commands run. */
  const expectFolder = (name = 'Calendars') => expect.poll(() => text('footer')).toContain(name);
  const press = (button: string, dialog?: string) =>
    expect.poll(() => app.clickButton(button, dialog), { message: `the button ${button}` }).toBe(true);
  const pageErrors = () => app.evaluate(() => (globalThis as unknown as { pageErrors: string[] }).pageErrors);
  const saved = () =>
    readdirSync(folder)
      .filter((f) => f.endsWith('.ics'))
      .map((f) => readFileSync(path.join(folder, f), 'utf8'))
      .join('\n');

  /** A new event with its popover still open, and `title` typed in it. */
  async function draft(title: string): Promise<void> {
    await app.press('n');
    await expect.poll(dialogTitle).toMatch(/^Edit /);
    await expect.poll(() => app.evaluate(() => document.activeElement?.tagName)).toBe('INPUT');
    await app.evaluate(() => (document.activeElement as HTMLInputElement).select());
    await app.type(title);
  }

  test.beforeEach(() => {
    // realpath: macOS's temp folder is behind a symlink, and the app may report or compare the real path.
    temp = realpathSync(mkdtempSync(path.join(tmpdir(), 'daybird-e2e-')));
    folder = path.join(temp, 'Calendars');
    cpSync(BASIC, folder, { recursive: true });
    running = [];
  });

  test.afterEach(async () => {
    for (const started of running) await started.stop();
    for (const profile of ['profile', 'other']) removePageStorage(path.join(temp, profile));
    if (existsSync(folder)) chmodSync(folder, 0o755);
    rmSync(temp, { recursive: true, force: true });
  });

  test('a first start asks for a folder once and keeps calendars in it', async () => {
    const fresh = { DAYBIRD_FOLDER: '' };
    app = launch([], fresh);
    await expectDialog('Where should Daybird keep calendars?');
    await press('Use Documents/Daybird');
    await expectDialog(null);
    await expectView('Week view');
    const home = path.join(temp, 'Documents', 'Daybird');
    await expect
      .poll(() => existsSync(path.join(home, 'Calendar.ics')), {
        message: 'the first calendar is a file in the chosen folder',
      })
      .toBe(true);
    expect((await app.window()).visible, 'no window shows on the screen').toBe(false);
    expect(await pageErrors()).toEqual([]);
    await app.quit();
    expect(readFileSync(path.join(temp, 'profile', 'folder.json'), 'utf8'), 'what the CLI reads').toBe(
      `${JSON.stringify({ path: home }, null, 2)}\n`,
    );

    app = launch([], fresh);
    await expect.poll(() => text('footer'), { message: 'the folder is remembered' }).toContain('Daybird');
    expect(await dialogTitle()).toBeNull();
    await app.quit();

    // A folder that went away is reported, not made again.
    rmSync(home, { recursive: true });
    app = launch([], fresh);
    await expect.poll(dialogTitle).not.toBeNull();
    expect(existsSync(home)).toBe(false);
    expect(await pageErrors()).toEqual([]);
  });

  test('an .ics file the app is started with offers to import it into a calendar', async () => {
    const invite = path.join(temp, 'Invite.ics');
    writeFileSync(invite, calendar('Design review', Date.UTC(2026, 10, 18, 15)));
    app = launch([invite]);
    await expectDialog('Import Invite.ics');
    await app.evaluate(() => {
      const select = document.querySelector<HTMLSelectElement>('[role=dialog] select')!;
      select.value = [...select.options].find((o) => o.text === 'Home')!.value;
      select.dispatchEvent(new Event('change', { bubbles: true }));
    });
    await press('Import', 'Import Invite.ics');
    await expectDialog(null);
    await expect
      .poll(() => readFileSync(path.join(folder, 'Home.ics'), 'utf8'), {
        message: 'the event is saved in the calendar chosen',
      })
      .toContain('SUMMARY:Design review');
    expect(await pageErrors()).toEqual([]);
  });

  test('files opened while the app runs come forward and are offered in turn', async () => {
    const files = ['One.ics', 'Two.ics', 'Three.ics'].map((name) => path.join(temp, name));
    for (const file of files) writeFileSync(file, calendar(path.basename(file), Date.now()));
    app = launch();
    await expectView('Week view');

    // A second start, as Windows and Linux open a file, hands its file over and ends.
    const second = launch([files[0]!]);
    expect(await second.exited, 'the second copy ends').toBe(0);
    await expectDialog('Import One.ics');
    expect((await app.log()).shown).toBeGreaterThan(0);
    if (MAC) {
      const before = (await app.log()).shown;
      await app.openFiles(files[1]!, files[2]!, path.join(temp, 'notes.txt'));
      await expect.poll(async () => (await app.log()).shown).toBe(before + 1);
      await press('Cancel', 'Import One.ics');
      await expectDialog('Import Two.ics');
      await press('Cancel', 'Import Two.ics');
      await expectDialog('Import Three.ics');
    }
    expect(await pageErrors()).toEqual([]);

    // Another profile is another app: it starts beside this one.
    const other = launch([], { DAYBIRD_USER_DATA: path.join(temp, 'other') });
    expect((await other.window()).visible).toBe(false);
    expect(other.process.exitCode).toBeNull();
  });

  test('the menu bar runs commands, and quitting waits for the page to finish saving', async () => {
    app = launch();
    await expectView('Week view');
    await expect.poll(() => app.checked('view.month').catch(() => null)).toBe(false);
    await app.clickMenu('view.month');
    await expectView('Month view');
    await expect.poll(() => app.checked('view.month'), { message: 'the menu follows' }).toBe(true);
    // A menu item counts as the user's own click, so Copy Event may write to the clipboard.
    await app.evaluate(() => {
      const page = globalThis as unknown as {
        daybirdNative: { onCommand(handler: () => void): void };
        active: boolean[];
      };
      page.active = [];
      page.daybirdNative.onCommand(() => page.active.push(navigator.userActivation.isActive));
    });
    await app.clickMenu('view.week');
    await expectView('Week view');
    expect(await app.evaluate(() => (globalThis as unknown as { active: boolean[] }).active)).toEqual([true]);

    // An edit still in the popover is saved before the app ends: the page answers the request to quit.
    await draft('Closing time');
    const start = Date.now();
    await app.quit();
    expect(Date.now() - start, 'the page answered before the 3 s fallback').toBeLessThan(3500);
    expect(app.process.exitCode).toBe(0);
    expect(saved()).toContain('SUMMARY:Closing time');
  });

  test('quitting from the Dock or by shutting down saves too', async () => {
    test.skip(!MAC, 'Only macOS asks an app to quit this way.');
    app = launch();
    await expectFolder();
    await draft('Logging out');
    const start = Date.now();
    await app.quit('terminate');
    expect(Date.now() - start, 'the page answered before the 3 s fallback').toBeLessThan(3500);
    expect(app.process.exitCode).toBe(0);
    expect(saved()).toContain('SUMMARY:Logging out');
  });

  test('a page that hangs does not keep the app open', async () => {
    app = launch();
    await expectView('Week view');
    app.request('eval', 'for (;;);').catch(() => {});
    const start = Date.now();
    await app.quit();
    expect(Date.now() - start).toBeGreaterThan(3500);
    expect(Date.now() - start).toBeLessThan(7000);
  });

  test('work that could not be saved is offered again at the next start', async () => {
    test.skip(process.platform === 'win32', 'Windows has no read-only folders.');
    app = launch();
    await expectFolder();
    await draft('Kept');
    // The last save has gone through: no lock file is left either.
    await expect.poll(saved).toContain('SUMMARY:Kept\r\n');
    await expect.poll(() => readdirSync(folder).filter((f) => f.startsWith('.'))).toEqual([]);
    chmodSync(folder, 0o555);
    await app.type(' safe');
    await app.quit();
    expect(saved()).not.toContain('Kept safe');
    chmodSync(folder, 0o755);

    app = launch();
    await expectDialog('Restore unsaved changes?');
    await press('Restore');
    await expect.poll(saved).toContain('SUMMARY:Kept safe');
  });

  test('closing the window keeps reminders ringing, and a click on one shows its event', async () => {
    test.skip(!MAC, 'Closing the window quits on Windows and Linux.');
    const start = Math.ceil(Date.now() / 1000) * 1000 + 9000;
    writeFileSync(path.join(folder, 'Soon.ics'), calendar('Stand-up', start, true));
    app = launch();
    await expectView('Week view');
    await app.clickMenu('view.month');
    await expectView('Month view');
    await app.closeWindow();
    expect(app.process.exitCode, 'the app keeps running').toBeNull();

    await expect.poll(async () => (await app.log()).notifications.length, { timeout: 15_000 }).toBe(1);
    expect(Date.now() - start, 'on time').toBeLessThan(2000);
    const rung = (await app.log()).notifications[0]!;
    expect(rung.title).toBe('Stand-up');
    expect(rung.body).toMatch(/^(Today|\w+, \w+ \d+) at \d+:\d\d.* · Room 4$/);

    const before = (await app.log()).shown;
    await app.request('notification-click', rung.id);
    expect((await app.log()).shown, 'the window comes forward').toBe(before + 1);
    await expectView('Day view');
    await expect
      .poll(() => app.evaluate(() => document.querySelector('main [aria-pressed=true]')?.textContent))
      .toContain('Stand-up');

    // The Dock icon brings the window back, and a later start doesn't ring the same reminder again.
    await app.request('reopen');
    await expect.poll(async () => (await app.log()).shown).toBe(before + 2);
    expect(await pageErrors()).toEqual([]);
    await app.quit();
    app = launch();
    await expectView('Day view');
    await new Promise((resolve) => setTimeout(resolve, 500));
    expect((await app.log()).notifications).toEqual([]);
  });

  test('dialogs open a folder, import a file and export calendars', async () => {
    app = launch();
    await expectFolder();
    // Nobody answers: cancelled, with nothing said.
    await app.clickMenu('file.import');
    await app.clickMenu('file.exportAll');
    await expect.poll(async () => (await app.log()).dialogs).toEqual(['Import', 'Export']);
    expect(await dialogTitle()).toBeNull();

    const invite = path.join(temp, 'Käse & more.ics');
    writeFileSync(invite, calendar('Über café', Date.now()));
    await app.answerDialog(invite);
    await app.clickMenu('file.import');
    await expectDialog('Import Käse & more.ics');
    await press('Import');
    await expect.poll(saved).toContain('SUMMARY:Über café');

    const zip = path.join(temp, 'All.zip');
    await app.answerDialog(zip);
    await app.clickMenu('file.exportAll');
    await expect.poll(() => existsSync(zip)).toBe(true);
    const bytes = readFileSync(zip);
    expect(bytes.subarray(0, 2).toString()).toBe('PK');
    expect(bytes.includes('Home.ics')).toBe(true);

    await app.answerDialog(path.join(temp, 'Gone.ics'));
    await app.clickMenu('file.import');
    await expect.poll(() => text('footer')).toContain('Couldn’t read Gone.ics: it’s gone');

    const next = path.join(temp, 'Other calendars');
    mkdirSync(next);
    writeFileSync(path.join(next, 'Trips.ics'), calendar('Ferry', Date.now()));
    await app.answerDialog(next);
    await app.clickMenu('file.openFolder');
    await expect.poll(() => text('footer')).toContain('Other calendars');
    await expect.poll(() => text('body')).toContain('Trips');
    expect((await app.log()).dialogs.at(-1)).toBe('Open Calendar Folder');
    expect(await pageErrors()).toEqual([]);
  });

  test('the settings of the Electron versions come along, once', async () => {
    const profile = path.join(temp, 'profile');
    cpSync(OLD_PROFILE, profile, { recursive: true });
    const theme = () => app.evaluate(() => document.documentElement.dataset.theme ?? 'auto');
    app = launch();
    await expectView('Week view');
    expect(await theme()).toBe('dark');
    await app.clickMenu('view.themeLight');
    await expect.poll(theme).toBe('light');
    await app.quit();
    app = launch();
    await expectView('Week view');
    expect(await theme(), 'the old settings don’t come back').toBe('light');
  });

  test('the toolbar is the title bar on a Mac, level with the traffic lights', async () => {
    test.skip(!MAC, 'Other systems keep their title bar.');
    app = launch();
    await expectView('Week view');
    const places = await app.evaluate(() => {
      const bar = document.querySelector('.db-toolbar')!;
      const button = bar.querySelector('button')!;
      const middle = (e: Element) => e.getBoundingClientRect().y + e.getBoundingClientRect().height / 2;
      const drags = (e: Element) => getComputedStyle(e).getPropertyValue('--app-region').trim();
      return {
        middle: middle(button),
        bar: drags(bar),
        button: drags(button),
        left: button.getBoundingClientRect().x,
      };
    });
    const { lights } = await app.window();
    expect(
      Math.abs(lights! - places.middle),
      `lights ${lights}, toolbar ${places.middle}`,
    ).toBeLessThanOrEqual(0.5);
    expect([places.bar, places.button]).toEqual(['drag', 'no-drag']);
    expect(places.left).toBeGreaterThanOrEqual(84);
  });

  test('the window shows nothing but Daybird', async () => {
    app = launch();
    await expectView('Week view');
    const address = await app.evaluate(() => {
      open('https://example.com/');
      location.href = 'https://example.com/';
      return location.href;
    });
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(await app.evaluate(() => location.href)).toBe(address);
    await expectView('Week view');
    // The web view's own right-click menu (Reload) stays away, except on text.
    const prevented = await app.evaluate(() => {
      const input = document.body.appendChild(document.createElement('input'));
      const menu = (target: Element) =>
        !target.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true }));
      const found = [menu(document.querySelector('.db-toolbar')!), menu(input)];
      input.remove();
      return found;
    });
    expect(prevented).toEqual([true, false]);
  });

  test('the page comes back when its process ends', async () => {
    test.skip(process.platform !== 'darwin', 'only the Mac’s web view can be asked to end it');
    app = launch();
    await expectView('Week view');
    await app.request('eval', 'globalThis.before = true');
    await app.request('crash');
    // A page that is gone doesn't answer, so each question has a time limit.
    const back = () =>
      Promise.race([
        app.request('eval', "!('before' in globalThis) && document.querySelector('button') !== null"),
        new Promise((resolve) => setTimeout(() => resolve('no answer'), 300)),
      ]);
    await expect.poll(back).toBe(true);
  });

  test('a headless run ends with whoever started it', async () => {
    app = launch();
    await expectView('Week view');
    app.process.stdin!.end();
    expect(await app.exited).toBe(0);
  });
});
