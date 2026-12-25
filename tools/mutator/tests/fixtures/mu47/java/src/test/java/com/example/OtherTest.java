package com.example;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class OtherTest {
    @Test
    public void eq() {
        assertTrue(Foo.eq(1, 1));
        assertFalse(Foo.eq(1, 2));
    }
}
