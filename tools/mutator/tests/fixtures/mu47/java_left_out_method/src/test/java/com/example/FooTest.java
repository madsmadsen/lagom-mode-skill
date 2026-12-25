package com.example;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class FooTest {
    @Test
    public void lt() {
        assertTrue(Foo.lt(1, 2));
        assertFalse(Foo.lt(1, 1));
    }

    @Test
    public void eq() {
        assertTrue(Foo.eq(1, 1));
        assertFalse(Foo.eq(1, 2));
    }
}
