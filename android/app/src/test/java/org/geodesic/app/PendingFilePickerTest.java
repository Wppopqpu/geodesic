package org.geodesic.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class PendingFilePickerTest {
    @Test
    public void cancelTakesTheRequestAndAllowsSaveAsAgain() {
        PendingFilePicker picker = new PendingFilePicker();

        assertTrue(picker.begin(7L, 2, "first.geodesic.lisp", null, "/cache/first"));
        PendingFilePicker.Request cancelled = picker.take();
        assertEquals(7L, cancelled.requestId);
        assertFalse(picker.isActive());

        assertTrue(picker.begin(8L, 2, "second.geodesic.lisp", null, "/cache/second"));
        assertEquals(8L, picker.peek().requestId);
    }

    @Test
    public void duplicateCallbackCannotTakeARequestTwice() {
        PendingFilePicker picker = new PendingFilePicker();
        assertTrue(picker.begin(11L, 2, "diagram.geodesic.lisp", null, "/cache/diagram"));

        assertEquals(11L, picker.take().requestId);
        assertNull(picker.take());
        assertFalse(picker.isActive());
    }

    @Test
    public void anActivityRecreationCanRestoreExactlyOnePendingRequest() {
        PendingFilePicker picker = new PendingFilePicker();
        assertTrue(picker.begin(19L, 0, "", null, null));

        PendingFilePicker.Request saved = picker.peek();
        PendingFilePicker restored = new PendingFilePicker();
        assertTrue(
                restored.begin(
                        saved.requestId,
                        saved.operation,
                        saved.displayName,
                        saved.location,
                        saved.cachePath));
        assertEquals(19L, restored.peek().requestId);
        assertFalse(picker.begin(20L, 2, "new.geodesic.lisp", null, "/cache/new"));
    }

    @Test
    public void invalidOrDuplicateStartsAreRejectedWithoutReplacingTheActiveRequest() {
        PendingFilePicker picker = new PendingFilePicker();

        assertFalse(picker.begin(0L, 2, "invalid.geodesic.lisp", null, "/cache/invalid"));
        assertTrue(picker.begin(23L, 2, "active.geodesic.lisp", null, "/cache/active"));
        assertFalse(picker.begin(24L, 2, "replacement.geodesic.lisp", null, "/cache/replacement"));
        assertEquals(23L, picker.peek().requestId);
    }
}
