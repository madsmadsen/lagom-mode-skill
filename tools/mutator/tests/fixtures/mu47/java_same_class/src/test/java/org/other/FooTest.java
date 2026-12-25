package org.other;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import com.example.Foo;
import org.junit.Test;

public class FooTest {
    @Test
    public void eq() {
        assertTrue(Foo.eq(1, 1));
        assertFalse(Foo.eq(1, 2));
    }
}
