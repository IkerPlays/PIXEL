package studio.iker.pixel;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.os.Bundle;
import android.os.FileObserver;
import android.widget.Toast;

import java.io.File;
import java.io.FileInputStream;
import java.io.InputStream;
import java.io.OutputStream;

/** The native activity plus the one thing native code cannot do: installing an update. */
public class PixelActivity extends NativeActivity {
    private static final String STATUS = "studio.iker.pixel.INSTALL_STATUS";
    private FileObserver observer;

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
        super.onCreate(state);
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
        if (!STATUS.equals(intent.getAction())) {
            return;
        }
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
            // Android's own confirmation window.
            startActivity((Intent) intent.getParcelableExtra(Intent.EXTRA_INTENT));
        } else if (status != PackageInstaller.STATUS_SUCCESS) {
            report("Update failed: " + intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
        }
    }

    private void report(final String message) {
        runOnUiThread(() -> Toast.makeText(this, message, Toast.LENGTH_LONG).show());
    }
}
