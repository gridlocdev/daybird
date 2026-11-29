/**
 * Agenda and search results are lists (PRD §6.4, §10): ↑ ↓ move the selection through the rows as drawn, and
 * deleting the selected event leaves the selection on the next row, or the one before when it was last.
 */
import type { AppController, OccurrenceRef } from './controller.ts';

/** How an occurrence is marked in the page (`data-occurrence`). A calendar's id is a file name, so has no "/". */
export const occurrenceKey = (o: OccurrenceRef): string => `${o.calendarId}/${o.uid}/${o.key ?? ''}`;

function refOf(mark: string): OccurrenceRef {
  const first = mark.indexOf('/');
  const last = mark.lastIndexOf('/');
  const key = mark.slice(last + 1);
  return {
    calendarId: mark.slice(0, first),
    uid: mark.slice(first + 1, last),
    key: key === '' ? null : Number(key),
  };
}

/** True while a list is in the view's place: search results, or Agenda. */
export function listShown(app: AppController): boolean {
  return !!app.search.value.trim() || (!app.trashShown.value && app.view.value === 'agenda');
}

/** The rows of the shown list, top to bottom. */
function rows(): OccurrenceRef[] {
  const found = document.querySelectorAll<HTMLElement>(
    'main.db-view:is(.db-view-agenda, .db-view-search) [data-occurrence]',
  );
  return [...found].map((el) => refOf(el.dataset.occurrence ?? ''));
}

/** Selects the row `step` from the selected one, or the first (last) when none is selected; it takes focus. */
export function stepList(app: AppController, step: 1 | -1): void {
  const list = rows();
  if (list.length === 0) return;
  const selected = app.selected.peek();
  const at = selected ? list.findIndex((r) => occurrenceKey(r) === occurrenceKey(selected)) : -1;
  const next = at < 0 ? (step > 0 ? 0 : list.length - 1) : Math.min(list.length - 1, Math.max(0, at + step));
  app.select(list[next]!);
}

/**
 * Where the selection goes when `ref` is deleted from a shown list: the next row that stays, else the one before.
 * Deleting more than this occurrence takes its whole series' rows. Null outside a list.
 */
export function afterDelete(app: AppController, ref: OccurrenceRef, onlyThis: boolean): OccurrenceRef | null {
  if (!listShown(app)) return null;
  const list = rows();
  const at = list.findIndex((r) => occurrenceKey(r) === occurrenceKey(ref));
  if (at < 0) return null;
  const stays = (r: OccurrenceRef) =>
    onlyThis ? occurrenceKey(r) !== occurrenceKey(ref) : r.calendarId !== ref.calendarId || r.uid !== ref.uid;
  return list.slice(at + 1).find(stays) ?? list.slice(0, at).reverse().find(stays) ?? null;
}
