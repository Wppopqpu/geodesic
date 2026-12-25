package org.geodesic.app;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.res.Configuration;
import android.database.Cursor;
import android.net.Uri;
import android.os.Bundle;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;

import androidx.activity.OnBackPressedCallback;
import androidx.activity.result.ActivityResultLauncher;
import androidx.activity.result.contract.ActivityResultContracts;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowInsetsCompat;

import com.google.androidgamesdk.GameActivity;
import com.google.androidgamesdk.gametextinput.State;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;

public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("geodesic_android");
    }

    // Keep in sync with `FileOperation` in
    // `crates/geodesic_android/src/file_picker.rs`.
    private static final int OP_OPEN = 0;
    private static final int OP_SAVE = 1;
    private static final int OP_SAVE_AS = 2;
    private static final int OP_EXPORT = 3;
    private static final int OP_EXPORT_AS = 4;
    private static final int OP_SAVE_EXISTING = 5;
    private static final int OP_EXPORT_PNG = 6;
    private static final int OP_EXPORT_PNG_AS = 7;

    // Keep in sync with `STATUS_*` in `file_picker.rs`.
    private static final int STATUS_OK = 0;
    private static final int STATUS_CANCELLED = 1;
    private static final int STATUS_FAILED = 2;

    private static final String MIME_PROJECT = "text/plain";
    private static final String MIME_GGB = "application/zip";
    private static final String MIME_SVG = "image/svg+xml";
    private static final String MIME_PNG = "image/png";
    private static final String MIME_BINARY = "application/octet-stream";

    private static final String STATE_OPERATION = "geodesic.file.operation";
    private static final String STATE_REQUEST_ID = "geodesic.file.requestId";
    private static final String STATE_DISPLAY_NAME = "geodesic.file.displayName";
    private static final String STATE_LOCATION = "geodesic.file.location";
    private static final String STATE_CACHE_PATH = "geodesic.file.cachePath";

    // Keep in sync with `CommandKey` in
    // `crates/geodesic_gui/src/soft_keyboard.rs`.
    private static final int COMMAND_KEY_ENTER = 0;
    private static final int COMMAND_KEY_BACKSPACE = 1;
    private static final int COMMAND_KEY_ARROW_UP = 2;
    private static final int COMMAND_KEY_ARROW_DOWN = 3;
    private static final int COMMAND_KEY_ARROW_LEFT = 4;
    private static final int COMMAND_KEY_ARROW_RIGHT = 5;

    private final PendingFilePicker pending = new PendingFilePicker();

    // Command text already forwarded to Rust from GameActivity's editor.
    private String forwardedText = "";

    private final ExecutorService fileWorker = Executors.newSingleThreadExecutor();
    private final ActivityResultLauncher<Intent> filePicker =
            registerForActivityResult(
                    new ActivityResultContracts.StartActivityForResult(),
                    result -> {
                        Intent data = result.getData();
                        Uri uri = data == null ? null : data.getData();
                        if (result.getResultCode() != Activity.RESULT_OK || uri == null) {
                            finishPending(STATUS_CANCELLED, null);
                            return;
                        }
                        PendingFilePicker.Request request = pending.take();
                        if (request == null) {
                            // A provider may deliver a duplicate result after the request was
                            // already consumed. It must not become a new native completion.
                            return;
                        }
                        int grantFlags = data.getFlags();
                        takePersistablePermission(uri, grantFlags);
                        try {
                            fileWorker.execute(
                                    () ->
                                            completePicker(
                                                    request.requestId,
                                                    request.operation,
                                                    uri,
                                                    request.cachePath,
                                                    request.displayName,
                                                    grantFlags));
                        } catch (RejectedExecutionException error) {
                            deleteCacheFile(request.cachePath);
                            nativeFilePickerResult(
                                    request.requestId,
                                    request.operation,
                                    STATUS_FAILED,
                                    "the activity is no longer accepting file work",
                                    null,
                                    null);
                        }
                    });

    // Last document per writable kind, so a plain Save writes back without
    // asking again. The Rust side decides when the last location is reused.
    private volatile Uri lastExportUri;
    private volatile String lastExportName;
    private volatile Uri lastPngUri;
    private volatile String lastPngName;

    private static native void nativeSetDarkMode(boolean darkMode);

    private static native void nativeSetKeyboardInset(float points);

    private static native void nativeCommandText(String text);

    private static native void nativeCommandKey(int key);

    private static native void nativeFilePickerResult(
            long requestId,
            int operation,
            int status,
            String displayName,
            String location,
            String cachePath);

    private static native void nativeBackPressed();

    private static native void nativeOnPause();

    private static native void nativeOnStop();

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        if (savedInstanceState != null) {
            int operation = savedInstanceState.getInt(STATE_OPERATION, -1);
            long requestId = savedInstanceState.getLong(STATE_REQUEST_ID, PendingFilePicker.NONE);
            pending.begin(
                    requestId,
                    operation,
                    savedInstanceState.getString(STATE_DISPLAY_NAME),
                    savedInstanceState.getString(STATE_LOCATION),
                    savedInstanceState.getString(STATE_CACHE_PATH));
        }
        syncDarkMode();
        installKeyboardInsetListener();
        installBackCallback();
    }

    /**
     * Routes back presses to Rust.
     *
     * The dispatcher callback is the legacy path on older releases and the
     * predictive-back path on Android 13+ when the manifest enables
     * {@code OnBackInvokedCallback}. Rust decides whether to close a surface or
     * leave the activity.
     */
    private void installBackCallback() {
        getOnBackPressedDispatcher()
                .addCallback(
                        this,
                        new OnBackPressedCallback(true) {
                            @Override
                            public void handleOnBackPressed() {
                                nativeBackPressed();
                            }
                        });
    }

    @Override
    protected void onPause() {
        // Report before super.onPause() suspends the native event loop, so the
        // final update can protect the document.
        nativeOnPause();
        super.onPause();
    }

    @Override
    protected void onStop() {
        nativeOnStop();
        super.onStop();
    }

    @Override
    protected void onSaveInstanceState(Bundle outState) {
        super.onSaveInstanceState(outState);
        PendingFilePicker.Request request = pending.peek();
        if (request != null) {
            outState.putInt(STATE_OPERATION, request.operation);
            outState.putLong(STATE_REQUEST_ID, request.requestId);
            outState.putString(STATE_DISPLAY_NAME, request.displayName);
            outState.putString(STATE_LOCATION, request.location);
            outState.putString(STATE_CACHE_PATH, request.cachePath);
        } else {
            outState.putInt(STATE_OPERATION, -1);
            outState.putLong(STATE_REQUEST_ID, PendingFilePicker.NONE);
        }
    }

    @Override
    protected void onDestroy() {
        fileWorker.shutdown();
        super.onDestroy();
    }

    /**
     * Starts a Storage Access Framework interaction. Called from Rust over JNI
     * on the Java main thread.
     */
    public void startFilePicker(
            long requestId, int operation, String displayName, String location, String cachePath) {
        runOnUiThread(() -> beginPicker(requestId, operation, displayName, location, cachePath));
    }

    private void beginPicker(
            long requestId, int operation, String displayName, String location, String cachePath) {
        if (!pending.begin(requestId, operation, displayName, location, cachePath)) {
            nativeFilePickerResult(
                    requestId, operation, STATUS_FAILED, "a file picker is already open", null, null);
            return;
        }
        switch (operation) {
            case OP_OPEN:
                launchOpen();
                break;
            case OP_SAVE:
                if (location == null) {
                    finishPending(STATUS_FAILED, "ordinary Save has no bound SAF location");
                } else {
                    PendingFilePicker.Request request = pending.take();
                    submitWriteBack(request, OP_SAVE, Uri.parse(location), displayName);
                }
                break;
            case OP_SAVE_AS:
                launchCreate(OP_SAVE_AS, displayName, ProjectFileNamePolicy.CREATE_MIME_TYPE);
                break;
            case OP_EXPORT:
                if (lastExportUri != null) {
                    Uri uri = lastExportUri;
                    String name = lastExportName;
                    PendingFilePicker.Request request = pending.take();
                    submitWriteBack(request, OP_EXPORT, uri, name);
                } else {
                    launchCreate(OP_EXPORT, displayName, MIME_SVG);
                }
                break;
            case OP_EXPORT_AS:
                launchCreate(OP_EXPORT_AS, displayName, MIME_SVG);
                break;
            case OP_EXPORT_PNG:
                if (lastPngUri != null) {
                    Uri uri = lastPngUri;
                    String name = lastPngName;
                    PendingFilePicker.Request request = pending.take();
                    submitWriteBack(request, OP_EXPORT_PNG, uri, name);
                } else {
                    launchCreate(OP_EXPORT_PNG, displayName, MIME_PNG);
                }
                break;
            case OP_EXPORT_PNG_AS:
                launchCreate(OP_EXPORT_PNG_AS, displayName, MIME_PNG);
                break;
            case OP_SAVE_EXISTING:
                // No remembered URI is associated with a document identity.
                finishPending(STATUS_CANCELLED, null);
                break;
            default:
                finishPending(STATUS_FAILED, "unknown file operation");
                break;
        }
    }

    private void launchOpen() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType("*/*");
        intent.putExtra(
                Intent.EXTRA_MIME_TYPES,
                new String[] {MIME_PROJECT, MIME_GGB, MIME_BINARY, MIME_SVG});
        filePicker.launch(intent);
    }

    private void launchCreate(int operation, String displayName, String mimeType) {
        Intent intent = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.setType(mimeType);
        intent.putExtra(Intent.EXTRA_TITLE, displayName);
        filePicker.launch(intent);
    }

    /**
     * Runs on the file worker thread after the picker returns a document.
     *
     * {@code requestedName} is the title the create intent asked for.
     * A provider may still append ".txt" despite the opaque create MIME; that is
     * undone here only when the provider returned exactly requestedName + ".txt".
     */
    private void completePicker(
            long requestId,
            int operation,
            Uri uri,
            String cachePath,
            String requestedName,
            int grantFlags) {
        if (operation == -1) {
            deleteCacheFile(cachePath);
            return;
        }
        try {
            String name = displayName(uri);
            if (operation == OP_OPEN) {
                File cache = File.createTempFile("opened-", ".bin", getCacheDir());
                try (InputStream input = getContentResolver().openInputStream(uri);
                        OutputStream output = new FileOutputStream(cache)) {
                    if (input == null) {
                        throw new IOException("the document has no readable stream");
                    }
                    copy(input, output);
                }
                nativeFilePickerResult(
                        requestId,
                        operation,
                        STATUS_OK,
                        name,
                        uri.toString(),
                        cache.getAbsolutePath());
            } else {
                if ((operation == OP_EXPORT_PNG || operation == OP_EXPORT_PNG_AS)
                        && !name.toLowerCase(java.util.Locale.ROOT).endsWith(".png")) {
                    throw new IOException("the PNG file name must end in .png");
                }
                if (((operation == OP_EXPORT || operation == OP_EXPORT_AS)
                                && uri.equals(lastPngUri))
                        || ((operation == OP_EXPORT_PNG || operation == OP_EXPORT_PNG_AS)
                                && uri.equals(lastExportUri))) {
                    throw new IOException("the selected location is already used by the other export format");
                }
                if (operation == OP_SAVE_AS
                        && ProjectFileNamePolicy.hasProviderAppendedDuplicate(requestedName, name)) {
                    deleteCreatedDocument(uri);
                    throw new IOException(
                            "the provider created a duplicate project name; the requested file was not overwritten");
                }
                if (ProjectFileNamePolicy.hasProviderAppendedTxt(requestedName, name)) {
                    Uri renamed = renameDocument(uri, requestedName);
                    // The provider may return a new URI after a successful rename. Re-apply the
                    // grant to that URI before opening its output stream.
                    takePersistablePermission(renamed, grantFlags);
                    String renamedName = displayName(renamed);
                    if (operation == OP_SAVE_AS
                            && ProjectFileNamePolicy.hasProviderAppendedDuplicate(
                                    requestedName, renamedName)) {
                        deleteCreatedDocument(renamed);
                        throw new IOException(
                                "the provider created a duplicate project name; the requested file was not overwritten");
                    }
                    if (ProjectFileNamePolicy.repairDecision(
                                    requestedName, name, renamedName)
                            != ProjectFileNamePolicy.RepairDecision.USE_RENAMED_NAME) {
                        throw new IOException(
                                "the provider did not preserve the requested project name");
                    }
                    uri = renamed;
                    name = renamedName;
                }
                writeCacheToUri(uri, cachePath);
                if (operation == OP_EXPORT_PNG || operation == OP_EXPORT_PNG_AS) {
                    lastPngUri = uri;
                    lastPngName = name;
                } else if (operation == OP_EXPORT || operation == OP_EXPORT_AS) {
                    lastExportUri = uri;
                    lastExportName = name;
                }
                nativeFilePickerResult(requestId, operation, STATUS_OK, name, uri.toString(), null);
            }
        } catch (Exception error) {
            nativeFilePickerResult(
                    requestId, operation, STATUS_FAILED, error.getMessage(), null, null);
        } finally {
            if (operation != OP_OPEN) {
                deleteCacheFile(cachePath);
            }
        }
    }

    /** Writes a staged document back to a location the user already chose. */
    private void writeBack(long requestId, int operation, Uri uri, String name, String cachePath) {
        try {
            writeCacheToUri(uri, cachePath);
            nativeFilePickerResult(requestId, operation, STATUS_OK, name, uri.toString(), null);
        } catch (Exception error) {
            if (operation == OP_EXPORT) {
                lastExportUri = null;
                lastExportName = null;
            } else if (operation == OP_EXPORT_PNG) {
                lastPngUri = null;
                lastPngName = null;
            }
            nativeFilePickerResult(
                    requestId, operation, STATUS_FAILED, error.getMessage(), null, null);
        } finally {
            deleteCacheFile(cachePath);
        }
    }

    private void submitWriteBack(PendingFilePicker.Request request, int operation, Uri uri, String name) {
        try {
            fileWorker.execute(
                    () -> writeBack(request.requestId, operation, uri, name, request.cachePath));
        } catch (RejectedExecutionException error) {
            deleteCacheFile(request.cachePath);
            if (operation == OP_EXPORT) {
                lastExportUri = null;
                lastExportName = null;
            } else {
                lastPngUri = null;
                lastPngName = null;
            }
            nativeFilePickerResult(
                    request.requestId,
                    operation,
                    STATUS_FAILED,
                    "the activity is no longer accepting file work",
                    null,
                    null);
        }
    }

    private void finishPending(int status, String message) {
        PendingFilePicker.Request request = pending.take();
        if (request != null) {
            nativeFilePickerResult(
                    request.requestId, request.operation, status, message, null, null);
            deleteCacheFile(request.cachePath);
        }
    }

    private void takePersistablePermission(Uri uri, int flags) {
        int persistable =
                flags
                        & (Intent.FLAG_GRANT_READ_URI_PERMISSION
                                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        if (persistable == 0) {
            return;
        }
        try {
            getContentResolver().takePersistableUriPermission(uri, persistable);
        } catch (SecurityException ignored) {
            // Some providers grant only a transient permission; it stays valid
            // for this activity's lifetime.
        }
    }

    private String displayName(Uri uri) {
        ContentResolver resolver = getContentResolver();
        try (Cursor cursor = resolver.query(uri, null, null, null, null)) {
            if (cursor != null) {
                int index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (index >= 0 && cursor.moveToFirst()) {
                    String name = cursor.getString(index);
                    if (name != null && !name.isEmpty()) {
                        return name;
                    }
                }
            }
        } catch (RuntimeException ignored) {
            // Fall back to the URI's last segment.
        }
        String segment = uri.getLastPathSegment();
        return segment == null ? "document" : segment;
    }

    /**
     * Renames a freshly created document.
     *
     * <p>A provider that cannot rename is a failed save. Keeping the original ".txt" document and
     * reporting success would make the native project appear to have been saved under the wrong
     * format extension.
     */
    private Uri renameDocument(Uri uri, String requestedName) throws IOException {
        try {
            Uri renamed = DocumentsContract.renameDocument(getContentResolver(), uri, requestedName);
            if (renamed == null) {
                throw new IOException("the provider could not rename the project document");
            }
            return renamed;
        } catch (Exception error) {
            if (error instanceof IOException) {
                throw (IOException) error;
            }
            throw new IOException("could not rename the project document", error);
        }
    }

    private void deleteCreatedDocument(Uri uri) throws IOException {
        try {
            if (!DocumentsContract.deleteDocument(getContentResolver(), uri)) {
                throw new IOException(
                        "could not delete the duplicate project document; the original was not overwritten");
            }
        } catch (Exception error) {
            if (error instanceof IOException) {
                throw (IOException) error;
            }
            throw new IOException(
                    "could not delete the duplicate project document; the original was not overwritten",
                    error);
        }
    }

    private void writeCacheToUri(Uri uri, String cachePath) throws IOException {
        if (cachePath == null) {
            throw new IOException("no staged document to write");
        }
        try (InputStream input = new FileInputStream(cachePath);
                OutputStream output = getContentResolver().openOutputStream(uri, "wt")) {
            if (output == null) {
                throw new IOException("the document has no writable stream");
            }
            copy(input, output);
        }
    }

    private static void deleteCacheFile(String path) {
        if (path != null) {
            new File(path).delete();
        }
    }

    private static void copy(InputStream input, OutputStream output) throws IOException {
        byte[] buffer = new byte[8192];
        int read;
        while ((read = input.read(buffer)) != -1) {
            output.write(buffer, 0, read);
        }
    }

    @Override
    public void onConfigurationChanged(Configuration newConfig) {
        super.onConfigurationChanged(newConfig);
        syncDarkMode();
    }

    private void syncDarkMode() {
        int uiMode = getResources().getConfiguration().uiMode;
        boolean darkMode =
                (uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES;
        nativeSetDarkMode(darkMode);
    }

    /**
     * Reports the IME inset to Rust. winit's Android backend does not deliver a content rect
     * change for the soft keyboard, so the GUI pads its bottom panels from this value instead.
     * The inset is converted from pixels to logical points (dp) for egui.
     */
    private void installKeyboardInsetListener() {
        View decorView = getWindow().getDecorView();
        ViewCompat.setOnApplyWindowInsetsListener(
                decorView,
                (view, windowInsets) -> {
                    float density = getResources().getDisplayMetrics().density;
                    int imeBottom =
                            windowInsets.getInsets(WindowInsetsCompat.Type.ime()).bottom;
                    nativeSetKeyboardInset(density > 0f ? imeBottom / density : 0f);
                    return windowInsets;
                });
        ViewCompat.requestApplyInsets(decorView);
    }

    /**
     * Replaces the text of GameActivity's IME editor with the focused egui text input. Called
     * from Rust whenever the mirrored text changes, so backspace has something to delete.
     */
    public void setImeText(String text) {
        runOnUiThread(
                () -> {
                    // The editor already holds this text after ordinary
                    // typing; restarting the IME for it would make it flicker.
                    if (text.equals(forwardedText)) {
                        return;
                    }
                    forwardedText = text;
                    setTextInputState(new State(text, text.length(), text.length(), -1, -1));
                });
    }

    /**
     * Forwards edits from GameActivity's IME editor to Rust.
     *
     * Composing text is not committed yet: forwarding it as text would duplicate the result
     * when the IME commits it, so it stays in the editor until then. Committed changes are
     * reduced to backspaces and appended text against the last forwarded state.
     */
    @Override
    public void stateChanged(State state, boolean dismissed) {
        super.stateChanged(state, dismissed);
        if (state == null) {
            return;
        }
        if (state.composingRegionStart >= 0
                && state.composingRegionStart != state.composingRegionEnd) {
            return;
        }
        String text = state.text == null ? "" : state.text;
        String previous = forwardedText;
        int prefix = commonPrefixLength(previous, text);
        // Count characters, not UTF-16 units, so a surrogate pair is one
        // backspace in the Rust text edit.
        int removed = previous.codePointCount(prefix, previous.length());
        for (int index = 0; index < removed; index++) {
            nativeCommandKey(COMMAND_KEY_BACKSPACE);
        }
        if (text.length() > prefix) {
            nativeCommandText(text.substring(prefix));
        }
        forwardedText = text;
    }

    /// Length of the shared prefix in UTF-16 units, never splitting a
    /// surrogate pair.
    private static int commonPrefixLength(String first, String second) {
        int limit = Math.min(first.length(), second.length());
        int index = 0;
        while (index < limit) {
            int firstCodePoint = first.codePointAt(index);
            int secondCodePoint = second.codePointAt(index);
            if (firstCodePoint != secondCodePoint) {
                break;
            }
            index += Character.charCount(firstCodePoint);
        }
        return index;
    }

    /** Sends the IME action key to Rust as Enter. */
    @Override
    public void onEditorAction(int actionCode) {
        super.onEditorAction(actionCode);
        if (actionCode == EditorInfo.IME_ACTION_DONE
                || actionCode == EditorInfo.IME_ACTION_GO
                || actionCode == EditorInfo.IME_ACTION_SEND) {
            nativeCommandKey(COMMAND_KEY_ENTER);
        }
    }

    /**
     * Routes the back key before the IME's input connection can eat it.
     *
     * While the keyboard is visible back hides it; otherwise it runs the same decision as the
     * back dispatcher, which Rust implements.
     */
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            if (event.getAction() == KeyEvent.ACTION_UP) {
                if (isSoftKeyboardVisible()) {
                    hideSoftInput();
                } else {
                    getOnBackPressedDispatcher().onBackPressed();
                }
            }
            return true;
        }
        return super.dispatchKeyEvent(event);
    }

    private boolean isSoftKeyboardVisible() {
        WindowInsetsCompat insets =
                ViewCompat.getRootWindowInsets(getWindow().getDecorView());
        return insets != null && insets.isVisible(WindowInsetsCompat.Type.ime());
    }

    private void hideSoftInput() {
        InputMethodManager manager =
                (InputMethodManager) getSystemService(INPUT_METHOD_SERVICE);
        if (manager != null) {
            manager.hideSoftInputFromWindow(mSurfaceView.getWindowToken(), 0);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);

        if (hasFocus) {
            hideSystemUi();
        }
    }

    private void hideSystemUi() {
        View decorView = getWindow().getDecorView();
        decorView.setSystemUiVisibility(
                View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                        | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                        | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_FULLSCREEN);
    }
}
