const test = require('node:test');
const assert = require('node:assert');
const { eq } = require('../pkg/foo');

test('eq', () => {
  assert.strictEqual(eq(1, 1), true);
  assert.strictEqual(eq(1, 2), false);
});
