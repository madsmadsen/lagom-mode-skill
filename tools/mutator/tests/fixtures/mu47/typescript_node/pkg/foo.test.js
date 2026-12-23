const test = require('node:test');
const assert = require('node:assert');
const { lt } = require('./foo');

test('lt', () => {
  assert.strictEqual(lt(1, 2), true);
  assert.strictEqual(lt(1, 1), false);
});
