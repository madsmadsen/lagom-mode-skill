import unittest

from pkg.foo import lt


class FooTest(unittest.TestCase):
    def test_lt(self):
        self.assertTrue(lt(1, 2))
        self.assertFalse(lt(1, 1))
