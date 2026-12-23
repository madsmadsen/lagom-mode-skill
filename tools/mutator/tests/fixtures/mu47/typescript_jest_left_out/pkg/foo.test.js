const { lt } = require('./foo');

test('lt', () => {
  expect(lt(1, 2)).toBe(true);
  expect(lt(1, 1)).toBe(false);
});
