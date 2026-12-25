package org.geodesic.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class ProjectFileNamePolicyTest {
    @Test
    public void projectCreationUsesOpaqueMimeType() {
        assertEquals("application/octet-stream", ProjectFileNamePolicy.CREATE_MIME_TYPE);
    }

    @Test
    public void detectsOnlyTheExactProviderTxtAppend() {
        assertTrue(
                ProjectFileNamePolicy.hasProviderAppendedTxt(
                        "diagram.geodesic.lisp", "diagram.geodesic.lisp.txt"));
        assertFalse(
                ProjectFileNamePolicy.hasProviderAppendedTxt(
                        "diagram.geodesic.lisp", "diagram.geodesic.lisp (1).txt"));
        assertFalse(
                ProjectFileNamePolicy.hasProviderAppendedTxt(
                        "diagram.geodesic.lisp", "diagram.txt"));
        assertFalse(
                ProjectFileNamePolicy.hasProviderAppendedTxt(
                        "diagram.geodesic.lisp.txt", "diagram.geodesic.lisp.txt.txt"));
    }

    @Test
    public void keepsAUserEditedNameAndProviderDuplicate() {
        assertEquals(
                ProjectFileNamePolicy.RepairDecision.KEEP_PROVIDER_NAME,
                ProjectFileNamePolicy.repairDecision(
                        "diagram.geodesic.lisp", "my-project.geodesic.lisp", null));
        assertEquals(
                ProjectFileNamePolicy.RepairDecision.KEEP_PROVIDER_NAME,
                ProjectFileNamePolicy.repairDecision(
                        "diagram.geodesic.lisp",
                        "diagram.geodesic.lisp (1).txt",
                        "diagram.geodesic.lisp"));
    }

    @Test
    public void requiresAnExactNameAfterRename() {
        assertEquals(
                ProjectFileNamePolicy.RepairDecision.USE_RENAMED_NAME,
                ProjectFileNamePolicy.repairDecision(
                        "diagram.geodesic.lisp",
                        "diagram.geodesic.lisp.txt",
                        "diagram.geodesic.lisp"));
        assertEquals(
                ProjectFileNamePolicy.RepairDecision.FAIL,
                ProjectFileNamePolicy.repairDecision(
                        "diagram.geodesic.lisp",
                        "diagram.geodesic.lisp.txt",
                        null));
        assertEquals(
                ProjectFileNamePolicy.RepairDecision.FAIL,
                ProjectFileNamePolicy.repairDecision(
                        "diagram.geodesic.lisp",
                        "diagram.geodesic.lisp.txt",
                        "diagram.geodesic.lisp (1)"));
    }

    @Test
    public void detectsProviderDuplicateNamesWithoutGuessingAnOriginalUri() {
        assertTrue(
                ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                        "diagram.geodesic.lisp", "diagram (1).geodesic.lisp"));
        assertTrue(
                ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                        "diagram.lisp", "diagram (12).lisp"));
        assertTrue(
                ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                        "diagram.geodesic.lisp", "diagram.geodesic.lisp (1)"));
        assertFalse(
                ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                        "diagram.geodesic.lisp", "other.geodesic.lisp"));
        assertFalse(
                ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                        "diagram.geodesic.lisp", "diagram (x).geodesic.lisp"));
    }
}
