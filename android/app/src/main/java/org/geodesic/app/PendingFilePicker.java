package org.geodesic.app;

/**
 * Owns the one Storage Access Framework request which a MainActivity instance may have open.
 *
 * <p>Taking a request clears it before asynchronous file work starts. A repeated activity-result
 * callback therefore cannot start a second worker or report a second native result.
 */
final class PendingFilePicker {
    static final long NONE = -1L;

    static final class Request {
        final long requestId;
        final int operation;
        final String displayName;
        final String location;
        final String cachePath;

        Request(long requestId, int operation, String displayName, String location, String cachePath) {
            this.requestId = requestId;
            this.operation = operation;
            this.displayName = displayName;
            this.location = location;
            this.cachePath = cachePath;
        }
    }

    private Request request;

    boolean begin(long requestId, int operation, String displayName, String location, String cachePath) {
        if (requestId <= 0L || request != null) {
            return false;
        }
        request = new Request(requestId, operation, displayName, location, cachePath);
        return true;
    }

    boolean isActive() {
        return request != null;
    }

    Request take() {
        Request result = request;
        request = null;
        return result;
    }

    Request peek() {
        return request;
    }

    void clear() {
        request = null;
    }
}
