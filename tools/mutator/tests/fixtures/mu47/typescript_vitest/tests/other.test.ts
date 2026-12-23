import { expect, test } from 'vitest';
import { eq } from '../pkg/foo';

test('eq', () => {
  expect(eq(1, 1)).toBe(true);
  expect(eq(1, 2)).toBe(false);
});
