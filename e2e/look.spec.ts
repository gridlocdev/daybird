// Appearance: light, dark, accent colours and the week settings (PRD §5.1, §13).
import { expect, openApp, test } from './fixtures.ts';

test.describe('Appearance', () => {
  test.beforeEach(async ({ seed, page }) => {
    seed('basic');
    await openApp(page);
  });

  test('looks right in light and dark', async ({ page }) => {
    await expect(page).toHaveScreenshot('week-light.png');
    await page.emulateMedia({ colorScheme: 'dark' });
    await expect(page).toHaveScreenshot('week-dark.png');
    await page.keyboard.press('m');
    await expect(page).toHaveScreenshot('month-dark.png');
  });

  test('Settings changes the time format and the hour a day opens at', async ({ page }) => {
    await page.keyboard.press('ControlOrMeta+Comma');
    const settings = page.getByRole('dialog', { name: 'Settings' });
    await settings.getByLabel('Time format').selectOption({ label: '24-hour' });
    await settings.getByLabel('Day starts at').selectOption('6');
    await page.keyboard.press('Escape');
    await expect(page.getByRole('main').getByText('13:00', { exact: true })).toHaveCount(1);
    // A week without today opens at the first visible hour (§6.1).
    await page.keyboard.press('j');
    // The grid's scroll position, read from the element that scrolls around the first day's column.
    const top = await page
      .getByRole('main')
      .getByRole('group', { name: /^\w+day, \w+ \d+$/ })
      .first()
      .evaluate((el) => {
        let at: Element | null = el;
        while (at && at.scrollHeight <= at.clientHeight) at = at.parentElement;
        return at?.scrollTop ?? 0;
      });
    // 48 px an hour: the grid opens just above 6:00, not at the 8:00 default.
    expect(top).toBeGreaterThan(5 * 48);
    expect(top).toBeLessThanOrEqual(6 * 48);
  });

  test('Settings changes the theme, the accent and the first day of the week, and a reload keeps them', async ({
    page,
  }) => {
    await page.keyboard.press('ControlOrMeta+Comma');
    const settings = page.getByRole('dialog', { name: 'Settings' });
    await settings.getByRole('radio', { name: 'Dark' }).click();
    await settings.getByRole('radio', { name: 'Green' }).click();
    await settings.getByLabel('Week starts on').selectOption({ label: 'Monday' });
    await page.keyboard.press('Escape');
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(page.locator('html')).toHaveAttribute('data-accent', 'green');
    await expect(page.locator('h1.db-range-title')).toContainText('Nov 16 – 22');
    await openApp(page);
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    await expect(page.locator('h1.db-range-title')).toContainText('Nov 16 – 22');
  });

  test('week numbers show in the month view when turned on', async ({ page }) => {
    await page.keyboard.press('m');
    await page.keyboard.press('ControlOrMeta+Comma');
    await page.getByRole('dialog', { name: 'Settings' }).getByLabel('Week numbers').check();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('main', { name: 'Month view' })).toContainText('47');
  });

  test('form controls share one finished look: selects leave room for their chevron, no default grips', async ({
    page,
  }) => {
    await page.keyboard.press('n');
    const popover = page.getByRole('dialog');
    const style = (name: string, props: string[]) =>
      popover.getByLabel(name, { exact: true }).evaluate((el, ps) => {
        const cs = getComputedStyle(el);
        return Object.fromEntries(ps.map((p) => [p, cs.getPropertyValue(p)]));
      }, props);
    const title = await popover
      .getByRole('textbox')
      .first()
      .evaluate((el) => getComputedStyle(el).outlineOffset);
    expect(parseFloat(title)).toBeLessThan(0);
    const selects = popover.getByRole('combobox');
    await expect(selects).toHaveCount(2);
    for (const select of await selects.all()) {
      const s = await select.evaluate((el) => {
        const cs = getComputedStyle(el);
        return { appearance: cs.appearance, paddingRight: cs.paddingRight, size: cs.backgroundSize };
      });
      expect(s.appearance).toBe('none');
      // The chevron sits 9px from the edge and is 12px wide; the text must stop before it.
      expect(parseFloat(s.paddingRight)).toBeGreaterThan(parseFloat(s.size) + 9);
    }
    const notes = await style('Notes', ['resize']);
    expect(notes.resize).toBe('none');
    // All-day is the app's own 16px box, filled with the accent and a tick when checked, not the browser's grey box.
    const allDay = popover.getByRole('checkbox', { name: 'All-day' });
    const box = () =>
      allDay.evaluate((el) => {
        const cs = getComputedStyle(el);
        return {
          appearance: cs.appearance,
          width: cs.width,
          fill: cs.backgroundColor,
          tick: cs.backgroundImage,
        };
      });
    const off = await box();
    expect(off).toMatchObject({ appearance: 'none', width: '16px', tick: 'none' });
    await allDay.check();
    const on = await box();
    expect(on.tick).toContain('svg');
    expect(on.fill).not.toBe(off.fill);
    await allDay.uncheck();
  });

  test('columns line up: the mini month under its weekdays, the shortcut lists side by side', async ({
    page,
  }) => {
    // Each column's middle, so a day's margins don't count.
    const middles = (selector: string) =>
      page.locator(`.db-sidebar ${selector}`).evaluateAll((all) =>
        all.slice(0, 7).map((el) => {
          const box = el.getBoundingClientRect();
          return Math.round(box.x + box.width / 2);
        }),
      );
    expect(await middles('.db-mini-day')).toEqual(await middles('.db-mini-weekday'));
    await page.keyboard.press('ControlOrMeta+Slash');
    const headings = page
      .getByRole('dialog', { name: 'Keyboard Shortcuts' })
      .getByRole('heading', { level: 3 });
    await expect(headings.first()).toBeVisible();
    const tops = await headings.evaluateAll((all) => {
      const places = all.map((el) => el.getBoundingClientRect());
      const first = (x: number) => Math.min(...places.filter((p) => p.x === x).map((p) => p.y));
      return [...new Set(places.map((p) => p.x))].map(first);
    });
    expect(tops).toHaveLength(2);
    expect(Math.abs(tops[0]! - tops[1]!)).toBeLessThan(1);
  });

  test('reduced motion turns off every transition and animation', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const today = page.getByRole('button', { name: 'Today' });
    const motion = await today.evaluate((el) => {
      const cs = getComputedStyle(el);
      return { transition: cs.transitionDuration, animation: parseFloat(cs.animationDuration) };
    });
    expect(motion.transition).toBe('0s');
    expect(motion.animation).toBeLessThan(0.001);
  });
});
