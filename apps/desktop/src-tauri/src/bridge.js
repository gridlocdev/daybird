// Runs in the page before its own scripts: gives it `daybirdNative` (apps/web/src/app/native.ts), the only way it
// reaches the desktop app. `__HOST__` is replaced by the version, the window style, where the first start offers its
// folder and the settings to import.
(() => {
  const host = __HOST__;
  const call = (name, args) => globalThis.__TAURI_INTERNALS__.invoke(name, args);
  const tell = (name, args) => void call(name, args).catch((e) => console.warn(`${name} failed:`, e));

  // What the Electron versions kept in their own storage, once; anything this version saved already wins.
  for (const [key, value] of Object.entries(host.imported))
    if (localStorage.getItem(key) === null) localStorage.setItem(key, value);

  // Called by the Rust side as `__daybirdHost.command(id)`; the page listens with `onCommand(fn)`.
  const events = ['command', 'closeRequested', 'fullScreen', 'notificationClick', 'filesOpened', 'wake'];
  const listeners = Object.fromEntries(events.map((name) => [name, []]));
  const on = (name) => (fn) => void listeners[name].push(fn);
  const emit = (name) => [name, (value) => listeners[name].forEach((fn) => fn(value))];
  Object.defineProperty(globalThis, '__daybirdHost', {
    value: Object.freeze(Object.fromEntries(events.map(emit))),
  });

  // A file crosses as its raw bytes, after a line of JSON with the rest of the call or its answer.
  const withFile = (args, bytes) => {
    const head = new TextEncoder().encode(`${JSON.stringify(args)}\n`);
    const body = new Uint8Array(head.length + bytes.length);
    body.set(head);
    body.set(bytes, head.length);
    return body;
  };
  const read = async (path) => {
    const reply = new Uint8Array(await call('read_file', { path }));
    const end = reply.indexOf(10);
    const head = JSON.parse(new TextDecoder().decode(reply.subarray(0, end)));
    if (!head.ok) return head;
    return { ok: true, value: { bytes: reply.slice(end + 1), version: head.version } };
  };
  const file =
    (op) =>
    (...args) =>
      call('file', { op, args });

  Object.defineProperty(globalThis, 'daybirdNative', {
    value: Object.freeze({
      version: host.version,
      chrome: host.chrome,
      defaultPlace: host.defaultPlace,
      setMenu: (items) => tell('set_menu', { items }),
      onCommand: on('command'),
      onCloseRequested: on('closeRequested'),
      closeReady: () => tell('close_ready'),
      files: Object.freeze({
        list: file('list'),
        read,
        write: (path, bytes, options) => call('write_file', withFile([path, options], bytes)),
        move: file('move'),
        remove: file('remove'),
      }),
      folder: Object.freeze({
        current: () => call('folder_current'),
        choose: () => call('folder_choose'),
        useDefault: () => call('folder_use_default'),
      }),
      pickImport: () => call('pick_import'),
      saveCopy: (name, bytes) => call('save_copy', withFile([name], bytes)),
      onFullScreen: on('fullScreen'),
      notify: (reminder) => tell('notify', { reminder }),
      onNotificationClick: on('notificationClick'),
      wakeAt: (time) => tell('wake_at', { time }),
      onWake: on('wake'),
      onFilesOpened: on('filesOpened'),
      takeOpenedFiles: () => call('take_opened_files'),
    }),
  });

  // The web view's own right-click menu (spelling, Cut, Copy, Paste) belongs on text. The page opens its menus
  // itself; anywhere else the web view would offer to reload the page.
  addEventListener('contextmenu', (e) => {
    const field = e.target instanceof Element && e.target.closest('input, textarea, [contenteditable]');
    if (!field && !getSelection()?.toString().trim()) e.preventDefault();
  });

  // With no title bar, the toolbar drags the window and a double-click on it zooms the window. Styles mark the places
  // that drag (`--app-region: drag`) and the controls in them that don't (`no-drag`).
  if (host.chrome === 'unified')
    addEventListener('mousedown', (e) => {
      if (e.button !== 0 || e.defaultPrevented || !(e.target instanceof Element)) return;
      if (getComputedStyle(e.target).getPropertyValue('--app-region').trim() !== 'drag') return;
      e.preventDefault();
      tell(e.detail === 2 ? 'title_bar_double_click' : 'drag_window');
    });
})();
