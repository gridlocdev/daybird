/**
 * Files the user picks to import, and files saved to their computer (PRD §11), through the browser's own dialogs, or
 * the system's in the desktop app.
 */
import { after } from '@daybird/ui';
import { nativeBridge } from './native.ts';

/** A file the user picked. `text` fails when it can't be read. */
export interface PickedFile {
  readonly name: string;
  text(): Promise<string>;
}

/** Asks for a calendar file; null when the user cancels. */
export async function pickCalendarFile(): Promise<PickedFile | null> {
  const native = nativeBridge();
  if (!native) return pickFile('.ics,text/calendar');
  const file = await native.pickImport();
  if (!file) return null;
  return {
    name: file.name,
    text: () => (file.ok ? Promise.resolve(file.text) : Promise.reject(new Error(file.message))),
  };
}

function pickFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = accept;
    input.addEventListener('change', () => resolve(input.files?.[0] ?? null), { once: true });
    input.addEventListener('cancel', () => resolve(null), { once: true });
    input.click();
  });
}

/** Saves `data` as a file named `name`: a download in the browser, where the user says in the desktop app. */
export async function saveFile(
  name: string,
  data: Uint8Array<ArrayBuffer> | string,
  type: string,
): Promise<void> {
  const native = nativeBridge();
  if (native) {
    await native.saveCopy(name, typeof data === 'string' ? new TextEncoder().encode(data) : data);
    return;
  }
  const blob = new Blob([data], { type });
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  link.click();
  // The download has started by the next task; the URL can go.
  after(1_000, () => URL.revokeObjectURL(url));
}
