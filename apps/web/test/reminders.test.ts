import { describe, expect, it, vi } from 'vitest';
import { nativeWait } from '../src/index.ts';

/** The desktop app's clock: the test says when it calls. */
function bridge() {
  let wake = () => {};
  return { wakeAt: vi.fn(), onWake: (fn: () => void) => void (wake = fn), wake: () => wake() };
}

describe('nativeWait', () => {
  it('leaves the waiting to the desktop app, and calls back once', () => {
    vi.useFakeTimers({ now: 1_000 });
    try {
      const host = bridge();
      const wait = nativeWait(host);
      const fn = vi.fn();
      wait(60_000, fn);
      expect(host.wakeAt).toHaveBeenCalledExactlyOnceWith(61_000);
      vi.advanceTimersByTime(120_000);
      expect(fn).not.toHaveBeenCalled();
      host.wake();
      host.wake();
      expect(fn).toHaveBeenCalledOnce();
    } finally {
      vi.useRealTimers();
    }
  });

  it('forgets a wait that was called off, and only that one', () => {
    const host = bridge();
    const wait = nativeWait(host);
    const [first, second] = [vi.fn(), vi.fn()];
    const cancel = wait(1_000, first);
    cancel();
    host.wake();
    wait(1_000, second);
    cancel();
    host.wake();
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledOnce();
  });
});
