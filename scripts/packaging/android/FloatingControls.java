package studio.iker.pixel;

import android.content.Context;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Outline;
import android.graphics.PixelFormat;
import android.graphics.SurfaceTexture;
import android.graphics.drawable.GradientDrawable;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.ViewOutlineProvider;
import android.view.WindowManager;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.util.Collections;

/**
 * What floats over other applications during a capture: a small bar with the time,
 * pause, microphone and stop, and a round picture of the person from the front camera.
 */
final class FloatingControls {
    interface Actions {
        void pause();

        void mute();

        void stop();
    }

    private final Context context;
    private final WindowManager windows;
    private View bar;
    private View bubble;
    private TextView time;
    private TextView pause;
    private TextView microphone;
    private CameraDevice camera;

    private FloatingControls(Context context) {
        this.context = context;
        windows = context.getSystemService(WindowManager.class);
    }

    /** Returns null when the person has not allowed drawing over other applications. */
    static FloatingControls show(Context context, Actions actions, boolean withBar, boolean withCamera,
            boolean withMicrophone, boolean canPause) {
        if (!Settings.canDrawOverlays(context)) {
            return null;
        }
        FloatingControls controls = new FloatingControls(context);
        if (withBar) {
            controls.addBar(actions, withMicrophone, canPause);
        }
        if (withCamera) {
            controls.addCamera();
        }
        return controls;
    }

    private int dp(int value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    private TextView button(String label, Runnable action) {
        TextView view = new TextView(context);
        view.setText(label);
        view.setTextColor(Color.WHITE);
        view.setTextSize(18);
        view.setGravity(Gravity.CENTER);
        view.setMinWidth(dp(44));
        view.setMinHeight(dp(44));
        if (action != null) {
            view.setOnClickListener(v -> action.run());
        }
        return view;
    }

    private void addBar(Actions actions, boolean withMicrophone, boolean canPause) {
        LinearLayout row = new LinearLayout(context);
        row.setOrientation(LinearLayout.HORIZONTAL);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(8), dp(2), dp(8), dp(2));
        GradientDrawable back = new GradientDrawable();
        back.setColor(Color.argb(225, 24, 24, 30));
        back.setCornerRadius(dp(26));
        row.setBackground(back);
        time = button("\u25CF 00:00", null);
        time.setTextSize(14);
        time.setPadding(dp(8), 0, dp(8), 0);
        row.addView(time);
        if (canPause) {
            pause = button("\u2759\u2759", actions::pause);
            row.addView(pause);
        }
        if (withMicrophone) {
            microphone = button("\uD83C\uDFA4", actions::mute);
            row.addView(microphone);
        }
        TextView stop = button("\u25A0", actions::stop);
        stop.setTextColor(Color.rgb(255, 90, 100));
        row.addView(stop);
        bar = row;
        WindowManager.LayoutParams at = params(WindowManager.LayoutParams.WRAP_CONTENT,
                WindowManager.LayoutParams.WRAP_CONTENT, dp(12), dp(60));
        // The time label is the handle: the buttons keep their own taps.
        drag(time, row, at);
        windows.addView(row, at);
    }

    private static WindowManager.LayoutParams params(int width, int height, int x, int y) {
        WindowManager.LayoutParams params = new WindowManager.LayoutParams(width, height,
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY,
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE
                        | WindowManager.LayoutParams.FLAG_HARDWARE_ACCELERATED,
                PixelFormat.TRANSLUCENT);
        params.gravity = Gravity.TOP | Gravity.START;
        params.x = x;
        params.y = y;
        return params;
    }

    private void drag(View handle, View window, WindowManager.LayoutParams at) {
        handle.setOnTouchListener(new View.OnTouchListener() {
            private float x;
            private float y;

            @Override
            public boolean onTouch(View view, MotionEvent event) {
                if (event.getAction() == MotionEvent.ACTION_MOVE) {
                    at.x += Math.round(event.getRawX() - x);
                    at.y += Math.round(event.getRawY() - y);
                    windows.updateViewLayout(window, at);
                }
                x = event.getRawX();
                y = event.getRawY();
                return true;
            }
        });
    }

    private void addCamera() {
        TextureView picture = new TextureView(context);
        picture.setOutlineProvider(new ViewOutlineProvider() {
            @Override
            public void getOutline(View view, Outline outline) {
                outline.setOval(0, 0, view.getWidth(), view.getHeight());
            }
        });
        picture.setClipToOutline(true);
        picture.setSurfaceTextureListener(new TextureView.SurfaceTextureListener() {
            @Override
            public void onSurfaceTextureAvailable(SurfaceTexture surface, int width, int height) {
                // The camera gives 4:3; crop it to the circle instead of squeezing it.
                Matrix crop = new Matrix();
                boolean tall = context.getResources().getConfiguration().orientation
                        == Configuration.ORIENTATION_PORTRAIT;
                crop.setScale(tall ? 1f : 4f / 3f, tall ? 4f / 3f : 1f, width / 2f, height / 2f);
                picture.setTransform(crop);
                open(surface);
            }

            @Override
            public void onSurfaceTextureSizeChanged(SurfaceTexture surface, int width, int height) {
            }

            @Override
            public boolean onSurfaceTextureDestroyed(SurfaceTexture surface) {
                return true;
            }

            @Override
            public void onSurfaceTextureUpdated(SurfaceTexture surface) {
            }
        });
        bubble = picture;
        WindowManager.LayoutParams at = params(dp(130), dp(130), dp(16), dp(140));
        drag(picture, picture, at);
        windows.addView(picture, at);
    }

    @SuppressWarnings({"MissingPermission", "deprecation"})
    private void open(SurfaceTexture texture) {
        CameraManager cameras = context.getSystemService(CameraManager.class);
        Handler main = new Handler(Looper.getMainLooper());
        try {
            String chosen = null;
            for (String id : cameras.getCameraIdList()) {
                Integer facing = cameras.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING);
                if (chosen == null || (facing != null && facing == CameraCharacteristics.LENS_FACING_FRONT)) {
                    chosen = id;
                }
            }
            if (chosen == null) {
                return;
            }
            texture.setDefaultBufferSize(640, 480);
            Surface surface = new Surface(texture);
            cameras.openCamera(chosen, new CameraDevice.StateCallback() {
                @Override
                public void onOpened(CameraDevice device) {
                    if (bubble == null) {
                        device.close();
                        return;
                    }
                    camera = device;
                    try {
                        CaptureRequest.Builder request = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
                        request.addTarget(surface);
                        device.createCaptureSession(Collections.singletonList(surface),
                                new CameraCaptureSession.StateCallback() {
                                    @Override
                                    public void onConfigured(CameraCaptureSession session) {
                                        try {
                                            session.setRepeatingRequest(request.build(), null, main);
                                        } catch (CameraAccessException | IllegalStateException ignored) {
                                            // The bubble stays empty.
                                        }
                                    }

                                    @Override
                                    public void onConfigureFailed(CameraCaptureSession session) {
                                    }
                                }, main);
                    } catch (CameraAccessException | IllegalStateException ignored) {
                        // The bubble stays empty.
                    }
                }

                @Override
                public void onDisconnected(CameraDevice device) {
                    device.close();
                }

                @Override
                public void onError(CameraDevice device, int error) {
                    device.close();
                }
            }, main);
        } catch (CameraAccessException | SecurityException ignored) {
            // No camera to show.
        }
    }

    void show(long seconds, boolean paused, boolean muted) {
        if (time != null) {
            time.setText(String.format(java.util.Locale.US, "%s %02d:%02d", paused ? "\u2759\u2759" : "\u25CF",
                    seconds / 60, seconds % 60));
        }
        if (pause != null) {
            pause.setText(paused ? "\u25B6" : "\u2759\u2759");
        }
        if (microphone != null) {
            microphone.setAlpha(muted ? 0.3f : 1f);
        }
    }

    void remove() {
        if (camera != null) {
            camera.close();
            camera = null;
        }
        for (View view : new View[] {bar, bubble}) {
            if (view != null) {
                windows.removeView(view);
            }
        }
        bar = null;
        bubble = null;
    }
}
