// Desktop smoke test: the built Electron app starts headless (no window, Dock icon or system dialog) on a throwaway
// profile and shows the calendar. `just e2e-desktop` builds it first. The throwaway profile matters: the app must
// never read the owner's settings or calendars.
import {
  cpSync,
  existsSync,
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
import { _electron as electron } from '@playwright/test';
import { expect, test, waitForApp, watchErrors } from './fixtures.ts';

const DESKTOP = fileURLToPath(new URL('../apps/desktop', import.meta.url));
const BASIC = fileURLToPath(new URL('./fixtures/basic', import.meta.url));

const INVITE = [
  'BEGIN:VCALENDAR',
  'VERSION:2.0',
  'PRODID:-//Elsewhere//EN',
  'BEGIN:VEVENT',
  'UID:invite-1@elsewhere.test',
  'DTSTAMP:20261110T100000Z',
  'DTSTART:20261118T150000Z',
  'DTEND:20261118T160000Z',
  'SUMMARY:Design review',
  'END:VEVENT',
  'END:VCALENDAR',
  '',
].join('\r\n');

test.describe('Desktop, browser and NAS', () => {
  test('the desktop app starts headless, asks for a folder once and keeps calendars in it', async () => {
    // realpath: macOS's temp folder is behind a symlink, and the app may report or compare the real path.
    const temp = realpathSync(mkdtempSync(path.join(tmpdir(), 'daybird-e2e-')));
    const profile = path.join(temp, 'profile');
    const documents = path.join(temp, 'Documents');
    const launch = () =>
      electron.launch({
        cwd: DESKTOP,
        // The main script by name (the built one package.json points at), so nothing else is read as an argument.
        args: ['out/main.js'],
        env: {
          ...process.env,
          DAYBIRD_HEADLESS: '1',
          DAYBIRD_USER_DATA: profile,
          DAYBIRD_DOCUMENTS: documents,
        },
      });
    try {
      const app = await launch();
      try {
        expect(await app.evaluate(({ app }) => app.getPath('userData')), 'the throwaway profile').toBe(
          profile,
        );
        const window = await app.firstWindow();
        const errors = watchErrors(window);
        await waitForApp(window);
        const ask = window.getByRole('dialog', { name: 'Where should Daybird keep calendars?' });
        await expect(ask).toBeVisible();
        await ask.getByRole('button', { name: 'Use Documents/Daybird' }).click();
        await expect(ask).toBeHidden();
        await expect(window.getByRole('main', { name: 'Week view' })).toBeVisible();
        await expect
          .poll(() => existsSync(path.join(documents, 'Daybird', 'Calendar.ics')), {
            message: 'the first calendar is a file in the chosen folder',
          })
          .toBe(true);
        expect(
          await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows().some((w) => w.isVisible())),
          'no window shows on the screen',
        ).toBe(false);
        expect(errors).toEqual([]);
      } finally {
        await app.close();
      }

      const again = await launch();
      try {
        const window = await again.firstWindow();
        const errors = watchErrors(window);
        await waitForApp(window);
        await expect(
          window.getByRole('contentinfo').getByText('Daybird', { exact: true }),
          'the folder is remembered',
        ).toHaveText('Daybird');
        await expect(window.getByRole('dialog')).toHaveCount(0);
        expect(errors).toEqual([]);
      } finally {
        await again.close();
      }
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  });

  test('an .ics file the app is opened with offers to import it into a calendar', async () => {
    const temp = realpathSync(mkdtempSync(path.join(tmpdir(), 'daybird-e2e-')));
    const folder = path.join(temp, 'Calendars');
    cpSync(BASIC, folder, { recursive: true });
    const invite = path.join(temp, 'Invite.ics');
    writeFileSync(invite, INVITE);
    try {
      // As Windows and Linux pass a file opened from the Explorer; macOS sends the same through open-file.
      const app = await electron.launch({
        cwd: DESKTOP,
        args: ['out/main.js', invite],
        env: {
          ...process.env,
          DAYBIRD_HEADLESS: '1',
          DAYBIRD_USER_DATA: path.join(temp, 'profile'),
          DAYBIRD_DOCUMENTS: path.join(temp, 'Documents'),
          DAYBIRD_FOLDER: folder,
        },
      });
      try {
        const window = await app.firstWindow();
        const errors = watchErrors(window);
        await waitForApp(window);
        const ask = window.getByRole('dialog', { name: 'Import Invite.ics' });
        await expect(ask).toBeVisible();
        await ask.getByRole('combobox').selectOption({ label: 'Home' });
        await ask.getByRole('button', { name: 'Import' }).click();
        await expect(ask).toBeHidden();
        await expect
          .poll(() => readFileSync(path.join(folder, 'Home.ics'), 'utf8'), {
            message: 'the event is saved in the calendar chosen',
          })
          .toContain('SUMMARY:Design review');
        expect(errors).toEqual([]);
      } finally {
        await app.close();
      }
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  });

  test('the menu bar runs commands, and closing waits for the page to finish saving', async () => {
    const temp = realpathSync(mkdtempSync(path.join(tmpdir(), 'daybird-e2e-')));
    const folder = path.join(temp, 'Calendars');
    cpSync(BASIC, folder, { recursive: true });
    const saved = () =>
      readdirSync(folder)
        .filter((f) => f.endsWith('.ics'))
        .map((f) => readFileSync(path.join(folder, f), 'utf8'))
        .join('\n');
    try {
      const app = await electron.launch({
        cwd: DESKTOP,
        args: ['out/main.js'],
        env: {
          ...process.env,
          DAYBIRD_HEADLESS: '1',
          DAYBIRD_USER_DATA: path.join(temp, 'profile'),
          DAYBIRD_DOCUMENTS: path.join(temp, 'Documents'),
          DAYBIRD_FOLDER: folder,
        },
      });
      let closed = false;
      try {
        const window = await app.firstWindow();
        const errors = watchErrors(window);
        await waitForApp(window);

        // The page sends its commands to the native menu; choosing an item there runs it in the page.
        const clickMenu = (label: string) =>
          app.evaluate(({ Menu }, label) => {
            const find = (items: Electron.MenuItem[]): Electron.MenuItem | undefined => {
              for (const item of items) {
                if (item.label === label) return item;
                const inner = item.submenu ? find(item.submenu.items) : undefined;
                if (inner) return inner;
              }
              return undefined;
            };
            const item = find(Menu.getApplicationMenu()?.items ?? []);
            if (!item) return false;
            item.click();
            return true;
          }, label);
        await expect.poll(() => clickMenu('Month'), { message: 'the menu bar has Month' }).toBe(true);
        await expect(window.getByRole('main', { name: 'Month view' })).toBeVisible();
        await expect.poll(() => clickMenu('Week')).toBe(true);
        await expect(window.getByRole('main', { name: 'Week view' })).toBeVisible();

        // An edit still in the popover is saved before the window goes: the page answers the close request.
        await window.keyboard.press('n');
        const title = window.getByRole('dialog', { name: /^Edit / }).getByRole('textbox', { name: 'Title' });
        await title.fill('Closing time');
        const took = await app.evaluate(
          ({ BrowserWindow }) =>
            new Promise<number>((resolve) => {
              const w = BrowserWindow.getAllWindows()[0]!;
              const start = Date.now();
              w.once('closed', () => resolve(Date.now() - start));
              w.close();
            }),
        );
        closed = true;
        expect(took, 'the page answered before the 3 s fallback').toBeLessThan(3000);
        expect(saved()).toContain('SUMMARY:Closing time');
        expect(errors).toEqual([]);
      } finally {
        if (!closed) await app.close();
        else await app.close().catch(() => undefined);
      }
    } finally {
      rmSync(temp, { recursive: true, force: true });
    }
  });
});
