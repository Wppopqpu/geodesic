package org.geodesic.app;

/**
 * Pure policy for preserving the native project's filename through a document provider.
 *
 * <p>Some providers append {@code .txt} to a text document even when
 * {@link android.content.Intent#EXTRA_TITLE} already contains the native extension. The
 * provider's returned display name is the only signal available to distinguish that case from a
 * user-selected name, so repair is limited to an exact requested-name-plus-suffix match. A
 * provider-generated ordinal duplicate is treated as a failed Save As and never as an overwrite.
 */
final class ProjectFileNamePolicy {
    static final String CREATE_MIME_TYPE = "application/octet-stream";

    enum RepairDecision {
        KEEP_PROVIDER_NAME,
        USE_RENAMED_NAME,
        FAIL
    }

    private ProjectFileNamePolicy() {}

    static boolean hasProviderAppendedTxt(String requestedName, String returnedName) {
        return requestedName != null
                && !requestedName.endsWith(".txt")
                && returnedName != null
                && returnedName.equals(requestedName + ".txt");
    }

    static boolean hasProviderAppendedDuplicate(String requestedName, String returnedName) {
        if (requestedName == null
                || returnedName == null
                || requestedName.equals(returnedName)) {
            return false;
        }
        return returnedName.replaceFirst(" \\([0-9]+\\)", "").equals(requestedName);
    }

    /**
     * Validates the result of a provider rename.
     *
     * <p>A null renamed name represents a failed or unsupported rename. A provider that resolves a
     * collision to another name is also a failure: reporting that document as the requested native
     * project would hide the provider's actual result.
     */
    static RepairDecision repairDecision(
            String requestedName, String returnedName, String renamedName) {
        if (!hasProviderAppendedTxt(requestedName, returnedName)) {
            return RepairDecision.KEEP_PROVIDER_NAME;
        }
        return requestedName.equals(renamedName)
                ? RepairDecision.USE_RENAMED_NAME
                : RepairDecision.FAIL;
    }
}
