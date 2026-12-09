import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { appFile, dataPaths, defaultParent, isAppUrl } from '../src/index.ts';

describe('dataPaths', () => {
  it('moves the app files only when a check asks', () => {
    expect(dataPaths({})).toEqual({ userData: null, documents: null, folder: null });
    expect(
      dataPaths({ DAYBIRD_USER_DATA: '/tmp/check', DAYBIRD_DOCUMENTS: '/tmp/docs', DAYBIRD_FOLDER: 'cal' }),
    ).toEqual({
      userData: path.resolve('/tmp/check'),
      documents: path.resolve('/tmp/docs'),
      folder: path.resolve('cal'),
    });
  });
});

describe('defaultParent', () => {
  const home = path.resolve('/Users/someone');
  const documents = path.join(home, 'Documents');
  const icloud = path.join(home, 'Library', 'Mobile Documents', 'com~apple~CloudDocs');
  const base = { home, documents, checked: false };

  it('offers the root of iCloud Drive on a Mac that has it', () => {
    expect(defaultParent({ ...base, platform: 'darwin', exists: (p) => p === icloud })).toEqual({
      path: icloud,
      label: 'iCloud Drive',
    });
  });

  it('offers Documents on a Mac with iCloud Drive off', () => {
    expect(defaultParent({ ...base, platform: 'darwin', exists: () => false })).toEqual({
      path: documents,
      label: 'Documents',
    });
  });

  it('offers Documents on Linux and Windows', () => {
    for (const platform of ['linux', 'win32'] as const)
      expect(defaultParent({ ...base, platform, exists: () => true })).toEqual({
        path: documents,
        label: 'Documents',
      });
  });

  it('never reaches iCloud Drive in a check: it offers the overridden Documents folder', () => {
    const exists = (p: string) => {
      if (p === icloud) throw new Error('a check looked at iCloud Drive');
      return true;
    };
    const override = path.resolve('/tmp/check/Documents');
    expect(defaultParent({ home, documents: override, checked: true, platform: 'darwin', exists })).toEqual({
      path: override,
      label: 'Documents',
    });
  });
});

describe('app:// files', () => {
  const root = path.resolve('/app/web');

  it('serves only inside the web build', () => {
    expect(appFile(root, '/')).toBe(path.join(root, 'index.html'));
    expect(appFile(root, '/assets/index.js')).toBe(path.join(root, 'assets/index.js'));
    expect(appFile(root, '/../main.js')).toBeNull();
    expect(appFile(root, '/%2e%2e/main.js')).toBeNull();
    expect(appFile(root, '/%E0%A4%A')).toBeNull();
  });

  it('trusts only our own page', () => {
    expect(isAppUrl('app://daybird/index.html')).toBe(true);
    expect(isAppUrl('app://daybird.evil/index.html')).toBe(false);
    expect(isAppUrl('https://example.com/')).toBe(false);
    expect(isAppUrl(undefined)).toBe(false);
  });
});
