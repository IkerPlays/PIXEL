package studio.iker.pixel;

import android.Manifest;
import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.media.projection.MediaProjectionManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.FileObserver;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.view.View;
import android.widget.Toast;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * The native activity plus what native code cannot do on its own: installing updates, the
 * system file picker, saving to Downloads and knowing where the system bars are.
 */
public class PixelActivity extends NativeActivity {
    private static final String STATUS = "studio.iker.pixel.INSTALL_STATUS";
    private static final int PICK = 1;
    private static final int SCREEN = 2;
    private static final int PERMISSIONS = 3;
    /** What the capture now being set up was asked to do. */
    private HashMap<String, String> capture;
    private FileObserver observer;
    private FileObserver requests;
    private File data;
    private File bridge;

    @Override
    protected void onCreate(Bundle state) {
        File base = getExternalFilesDir(null);
        final File dir = new File(base != null ? base : getFilesDir(), "update");
        dir.mkdirs();
        // The updater renames a verified download to install.apk.
        observer = new FileObserver(dir.getPath(), FileObserver.MOVED_TO) {
            @Override
            public void onEvent(int event, String name) {
                if ("install.apk".equals(name)) {
                    install(new File(dir, name));
                }
            }
        };
        observer.startWatching();

        data = base != null ? base : getFilesDir();
        bridge = new File(data, "bridge");
        bridge.mkdirs();
        requests = new FileObserver(bridge.getPath(), FileObserver.MOVED_TO) {
            @Override
            public void onEvent(int event, String name) {
                if ("pick".equals(name)) {
                    final boolean many = "many".equals(read(name));
                    runOnUiThread(() -> pick(many));
                } else if ("capture".equals(name)) {
                    final String text = read(name);
                    // It can hold a stream key: it does not stay on disk.
                    new File(bridge, name).delete();
                    runOnUiThread(() -> capture(text));
                } else if ("publish".equals(name)) {
                    publish(new File(read(name)));
                }
            }
        };
        requests.startWatching();
        // Where the bundled FFmpeg lives; native code reads it as soon as it starts.
        write("libdir", getApplicationInfo().nativeLibraryDir);
        super.onCreate(state);
        watchInsets();
        if (state == null) {
            view(getIntent());
        }
    }

    /** Tells native code how much of the window the system bars and cutouts cover. */
    @SuppressWarnings("deprecation")
    private void watchInsets() {
        View decor = getWindow().getDecorView();
        decor.setOnApplyWindowInsetsListener((view, insets) -> {
            write("insets", insets.getSystemWindowInsetLeft() + " " + insets.getSystemWindowInsetTop()
                    + " " + insets.getSystemWindowInsetRight() + " " + insets.getSystemWindowInsetBottom());
            return view.onApplyWindowInsets(insets);
        });
        decor.requestApplyInsets();
    }

    private String read(String name) {
        try {
            return new String(Files.readAllBytes(new File(bridge, name).toPath()), StandardCharsets.UTF_8);
        } catch (IOException e) {
            return "";
        }
    }

    private void write(String name, String text) {
        try {
            File part = new File(bridge, name + ".part");
            Files.write(part.toPath(), text.getBytes(StandardCharsets.UTF_8));
            part.renameTo(new File(bridge, name));
        } catch (IOException e) {
            report(e.getMessage());
        }
    }

    private void pick(boolean many) {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT).setType("*/*");
        intent.addCategory(Intent.CATEGORY_OPENABLE);
        intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many);
        startActivityForResult(intent, PICK);
    }

    /** A line "key=value" per option; the action says what to do with the capture. */
    private void capture(String text) {
        HashMap<String, String> options = new HashMap<>();
        for (String line : text.split("\n")) {
            int equals = line.indexOf('=');
            if (equals > 0) {
                options.put(line.substring(0, equals), line.substring(equals + 1));
            }
        }
        String action = options.get("action");
        if ("stop".equals(action)) {
            startService(new Intent(this, CaptureService.class).setAction(CaptureService.STOP));
        } else if ("pause".equals(action)) {
            startService(new Intent(this, CaptureService.class).setAction(CaptureService.PAUSE));
        } else if ("start".equals(action)) {
            capture = options;
            askPermissions();
        }
    }

    private boolean wants(String option) {
        return "1".equals(capture.get(option));
    }

    private void askPermissions() {
        List<String> missing = new ArrayList<>();
        if ((wants("mic") || wants("device")) && !granted(Manifest.permission.RECORD_AUDIO)) {
            missing.add(Manifest.permission.RECORD_AUDIO);
        }
        if (wants("camera") && !granted(Manifest.permission.CAMERA)) {
            missing.add(Manifest.permission.CAMERA);
        }
        if (Build.VERSION.SDK_INT >= 33 && !granted("android.permission.POST_NOTIFICATIONS")) {
            missing.add("android.permission.POST_NOTIFICATIONS");
        }
        if (missing.isEmpty()) {
            askScreen();
        } else {
            requestPermissions(missing.toArray(new String[0]), PERMISSIONS);
        }
    }

    private boolean granted(String permission) {
        return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    @Override
    public void onRequestPermissionsResult(int request, String[] permissions, int[] results) {
        if (request != PERMISSIONS || capture == null) {
            return;
        }
        // Without the permission the capture goes on without that source.
        if (!granted(Manifest.permission.RECORD_AUDIO)) {
            capture.put("mic", "0");
            capture.put("device", "0");
        }
        if (!granted(Manifest.permission.CAMERA)) {
            capture.put("camera", "0");
        }
        askScreen();
    }

    private void askScreen() {
        // Floating windows are allowed on a settings screen, not with a dialog.
        if ((wants("floating") || wants("camera")) && !Settings.canDrawOverlays(this)) {
            state("overlay", "");
            startActivity(new Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                    Uri.parse("package:" + getPackageName())));
            capture = null;
            return;
        }
        MediaProjectionManager screen = getSystemService(MediaProjectionManager.class);
        startActivityForResult(screen.createScreenCaptureIntent(), SCREEN);
    }

    private void state(String state, String message) {
        write("capture-status", state + "\n0\n" + message);
    }

    private void start(int result, Intent grant) {
        if (result != RESULT_OK || grant == null) {
            state("done", "");
            capture = null;
            return;
        }
        Intent service = new Intent(this, CaptureService.class).setAction(CaptureService.START)
                .putExtra("code", result)
                .putExtra("grant", grant);
        for (Map.Entry<String, String> option : capture.entrySet()) {
            if (!"action".equals(option.getKey())) {
                service.putExtra(option.getKey(), option.getValue());
            }
        }
        capture = null;
        try {
            startForegroundService(service);
        } catch (RuntimeException e) {
            state("error", String.valueOf(e.getMessage()));
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent chosen) {
        super.onActivityResult(request, result, chosen);
        if (request == SCREEN && capture != null) {
            start(result, chosen);
            return;
        }
        if (request != PICK) {
            return;
        }
        final List<Uri> uris = new ArrayList<>();
        if (result == RESULT_OK && chosen != null) {
            if (chosen.getClipData() != null) {
                for (int i = 0; i < chosen.getClipData().getItemCount(); i++) {
                    uris.add(chosen.getClipData().getItemAt(i).getUri());
                }
            } else if (chosen.getData() != null) {
                uris.add(chosen.getData());
            }
        }
        new Thread(() -> copyPicked(uris, "picked")).start();
    }

    /** A project opened from another app, such as a file manager. */
    private void view(Intent intent) {
        if (Intent.ACTION_VIEW.equals(intent.getAction()) && intent.getData() != null) {
            final List<Uri> uris = new ArrayList<>();
            uris.add(intent.getData());
            new Thread(() -> copyPicked(uris, "opened")).start();
        }
    }

    /** Native code can only read plain files, so the chosen documents are copied. */
    private void copyPicked(List<Uri> uris, String answer) {
        StringBuilder paths = new StringBuilder();
        File imports = new File(data, "imports");
        imports.mkdirs();
        for (Uri uri : uris) {
            String name = "file";
            try (Cursor c = getContentResolver().query(uri, null, null, null, null)) {
                if (c != null && c.moveToFirst()) {
                    int column = c.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                    if (column >= 0) {
                        name = c.getString(column).replace('/', '_');
                    }
                }
            }
            File target = new File(imports, name);
            for (int n = 2; target.exists(); n++) {
                int dot = name.lastIndexOf('.');
                target = new File(imports, dot > 0
                        ? name.substring(0, dot) + " " + n + name.substring(dot)
                        : name + " " + n);
            }
            try (InputStream in = getContentResolver().openInputStream(uri);
                    OutputStream out = new FileOutputStream(target)) {
                copy(in, out);
                paths.append(target.getPath()).append('\n');
            } catch (Exception e) {
                report("Cannot read " + name + ": " + e.getMessage());
            }
        }
        write(answer, paths.toString());
    }

    private static void copy(InputStream in, OutputStream out) throws IOException {
        byte[] buffer = new byte[65536];
        for (int n; (n = in.read(buffer)) > 0; ) {
            out.write(buffer, 0, n);
        }
    }

    /** Puts a copy where other apps can see it: Downloads/PIXEL. */
    private void publish(File file) {
        if (Build.VERSION.SDK_INT < 29 || !file.isFile()) {
            return;
        }
        ContentValues values = new ContentValues();
        values.put(MediaStore.MediaColumns.DISPLAY_NAME, file.getName());
        values.put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream");
        values.put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS + "/PIXEL");
        try {
            Uri uri = getContentResolver().insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values);
            try (InputStream in = new FileInputStream(file);
                    OutputStream out = getContentResolver().openOutputStream(uri)) {
                copy(in, out);
            }
            report("Downloads/PIXEL/" + file.getName());
        } catch (Exception e) {
            report("Cannot copy to Downloads: " + e.getMessage());
        }
    }

    private void install(File apk) {
        try {
            PackageInstaller installer = getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            int id = installer.createSession(params);
            try (PackageInstaller.Session session = installer.openSession(id)) {
                try (InputStream in = new FileInputStream(apk);
                        OutputStream out = session.openWrite("app.apk", 0, apk.length())) {
                    byte[] buffer = new byte[65536];
                    for (int n; (n = in.read(buffer)) > 0; ) {
                        out.write(buffer, 0, n);
                    }
                    session.fsync(out);
                }
                Intent intent = new Intent(this, PixelActivity.class).setAction(STATUS);
                // FLAG_MUTABLE (0x02000000): the system adds the status extras.
                PendingIntent result = PendingIntent.getActivity(
                        this, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT | 0x02000000);
                session.commit(result.getIntentSender());
            }
        } catch (Exception e) {
            report("Update failed: " + e.getMessage());
        }
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        view(intent);
        if (!STATUS.equals(intent.getAction())) {
            return;
        }
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            // Android's own confirmation window.
            startActivity((Intent) intent.getParcelableExtra(Intent.EXTRA_INTENT));
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            String detail = String.valueOf(intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
            report(detail.contains("UPDATE_INCOMPATIBLE") || detail.contains("signatures")
                    ? "This version is signed with a different key. Save your work to Downloads, "
                            + "uninstall the app and install the new APK once."
                    : "Update failed: " + detail);
        }
    }

    private void report(final String message) {
        runOnUiThread(() -> Toast.makeText(this, message, Toast.LENGTH_LONG).show());
    }
}
