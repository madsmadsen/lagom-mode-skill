import { expect, test } from 'vitest';
import { lt } from './foo';

test('lt', () => {
  expect(lt(1, 2)).toBe(true);
  expect(lt(1, 1)).toBe(false);
});
