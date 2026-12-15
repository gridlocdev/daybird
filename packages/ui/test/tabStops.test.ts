import { h } from 'preact';
import { expect, it } from 'vitest';
import { makeControlsTabStops } from '../src/index.ts';

it('gives every control a tab index, and leaves one that has its own', () => {
  makeControlsTabStops();
  expect(h('button', null).props).toMatchObject({ tabIndex: 0 });
  expect(h('input', { type: 'checkbox' }).props).toMatchObject({ tabIndex: 0 });
  expect(h('button', { tabIndex: -1 }).props).toMatchObject({ tabIndex: -1 });
  expect(h('div', null).props).not.toHaveProperty('tabIndex');
});
