// Drives the desktop app for the checks. The app is a native program around the system's web view, which
// Playwright can't attach to, so a debug build answers requests on its stdin (apps/desktop/src-tauri/src/checks.rs).
import { spawn, type ChildProcess } from 'node:child_process';
import { createHash } from 'node:crypto';
import { rmSync } from 'node:fs';
import { homedir } from 'node:os';
import path from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const BINARY = fileURLToPath(
  new URL(
    `../apps/desktop/src-tauri/target/debug/daybird${process.platform === 'win32' ? '.exe' : ''}`,
    import.meta.url,
  ),
);

/** What a headless run would have shown (`HeadlessLog` in main.rs). */
export interface HeadlessLog {
  readonly dialogs: readonly string[];
  readonly notifications: readonly { readonly id: string; readonly title: string; readonly body: string }[];
  /** How often the window would have come forward. */
  readonly shown: number;
}

export interface WindowInfo {
  readonly visible: boolean;
  /** How far down the middle of the traffic lights is (macOS only). */
  readonly lights: number | null;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

interface Waiting {
  resolve(value: unknown): void;
  reject(error: Error): void;
}

/**
 * Removes what the page of a run on `profile` stored. macOS keeps that outside the profile, in a folder named for it
 * (`check_storage` in window.rs).
 */
export function removePageStorage(profile: string): void {
  if (process.platform !== 'darwin') return;
  const hex = createHash('sha256').update(profile).digest('hex');
  const id = hex.slice(0, 32).replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-');
  rmSync(path.join(homedir(), 'Library/WebKit/daybird/WebsiteDataStore', id), {
    recursive: true,
    force: true,
  });
}

export class DesktopApp {
  readonly process: ChildProcess;
  stderr = '';
  readonly exited: Promise<number | null>;
  readonly #waiting = new Map<number, Waiting>();
  #next = 1;

  constructor(env: NodeJS.ProcessEnv, args: readonly string[] = []) {
    this.process = spawn(BINARY, args, { env, stdio: ['pipe', 'pipe', 'pipe'] });
    this.process.stderr!.on('data', (chunk: Buffer) => (this.stderr += chunk.toString()));
    createInterface({ input: this.process.stdout! }).on('line', (line) => {
      const reply = JSON.parse(line) as { id: number; value?: unknown; error?: string };
      const waiting = this.#waiting.get(reply.id);
      this.#waiting.delete(reply.id);
      if (reply.error !== undefined) waiting?.reject(new Error(reply.error));
      else waiting?.resolve(reply.value);
    });
    this.exited = new Promise((resolve) => {
      this.process.once('exit', (code) => {
        for (const w of this.#waiting.values())
          w.reject(new Error(`The app quit (${code}).\n${this.stderr}`));
        this.#waiting.clear();
        resolve(code);
      });
    });
  }

  request(op: string, arg = ''): Promise<unknown> {
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      this.process.stdin!.write(`${JSON.stringify({ id, op, arg })}\n`);
    });
  }

  /** Runs `fn` in the page with `arg`, waiting for a promise it returns. */
  async evaluate<A, R>(fn: (arg: A) => R | Promise<R>, arg?: A): Promise<R> {
    const slot = `check${this.#next}`;
    await this.request(
      'eval',
      `globalThis.${slot} = null; Promise.resolve().then(() => (${fn.toString()})(${JSON.stringify(arg) ?? ''}))
        .then((value) => ({ value }), (e) => ({ error: String(e) })).then((r) => { globalThis.${slot} = r; }); true`,
    );
    for (;;) {
      const done = (await this.request('eval', `globalThis.${slot}`)) as { value: R; error?: string } | null;
      if (done?.error !== undefined) throw new Error(done.error);
      if (done) return done.value;
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  }

  /** Presses the button called `name`, in the dialog called `dialog` if given; false when there's no such button. */
  clickButton = (name: string, dialog?: string) =>
    this.evaluate(
      (want) => {
        const title = (d: Element) => document.getElementById(d.getAttribute('aria-labelledby') ?? '');
        const dialogs = [...document.querySelectorAll('[role=dialog]')];
        const root = want.dialog
          ? dialogs.find((d) => (title(d)?.textContent ?? d.getAttribute('aria-label')) === want.dialog)
          : document;
        const buttons = [...(root?.querySelectorAll('button') ?? [])];
        const named = (b: Element) => b.getAttribute('aria-label') ?? b.textContent?.trim();
        const button = buttons.find((b) => named(b) === want.name);
        button?.click();
        return button !== undefined;
      },
      { name, dialog },
    );

  /** Types into the focused field, as the keyboard does. */
  type = (text: string) =>
    this.evaluate((t) => {
      for (const key of t) {
        const target = document.activeElement ?? document.body;
        const down = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true });
        if (target.dispatchEvent(down)) document.execCommand('insertText', false, key);
      }
    }, text);

  /** Presses one key, with ⌘ (Ctrl elsewhere) when `mod` is set. */
  press = (key: string, mod = false) =>
    this.evaluate(
      (k) => {
        const held = k.mac ? { metaKey: k.mod } : { ctrlKey: k.mod };
        const init = { key: k.key, code: k.code, bubbles: true, cancelable: true, ...held };
        (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', init));
      },
      {
        key,
        code: key.length === 1 ? `Key${key.toUpperCase()}` : key,
        mod,
        mac: process.platform === 'darwin',
      },
    );

  window = () => this.request('window') as Promise<WindowInfo>;
  log = () => this.request('log') as Promise<HeadlessLog>;
  checked = (command: string) => this.request('checked', command) as Promise<boolean>;
  clickMenu = (command: string) => this.request('click', command);

  /** Closes the window as the user does. On a Mac the app keeps running. */
  closeWindow = () => this.request('close');
  /** Leaves `file` as the answer to the next dialog, which is cancelled otherwise. */
  answerDialog = (file: string) => this.request('answer', file);
  /** Opens files with the app as the Finder does (macOS only). */
  openFiles = (...files: string[]) => this.request('open-files', files.join('\n'));

  /** Ends the run without asking the page; a run that hangs is killed. */
  async stop(): Promise<void> {
    this.process.stdin?.end();
    const late = setTimeout(() => this.process.kill('SIGKILL'), 3000);
    await this.exited;
    clearTimeout(late);
  }

  /** Quits as ⌘Q does, or as the Dock and a shutdown do with `terminate`, and waits for the app to end. */
  async quit(how: 'menu' | 'terminate' = 'menu'): Promise<void> {
    if (this.process.exitCode !== null) return;
    (how === 'menu' ? this.clickMenu('app:quit') : this.request('terminate')).catch(() => {});
    await this.exited;
  }
}
