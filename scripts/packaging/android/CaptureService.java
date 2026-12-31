package studio.iker.pixel;

import android.app.Activity;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.ContentValues;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioPlaybackCaptureConfiguration;
import android.media.AudioRecord;
import android.media.MediaCodec;
import android.media.MediaCodecInfo;
import android.media.MediaFormat;
import android.media.MediaMuxer;
import android.media.MediaRecorder;
import android.media.projection.MediaProjection;
import android.media.projection.MediaProjectionManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.DisplayMetrics;
import android.view.Surface;
import android.view.WindowManager;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Locale;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Records the screen to an MP4 file or streams it, while the person uses other
 * applications. It runs in its own process, so it goes on even if PIXEL is closed,
 * and tells PIXEL how it is doing through a small status file.
 */
public class CaptureService extends Service implements FloatingControls.Actions {
    static final String START = "studio.iker.pixel.CAPTURE_START";
    static final String STOP = "studio.iker.pixel.CAPTURE_STOP";
    static final String PAUSE = "studio.iker.pixel.CAPTURE_PAUSE";
    private static final String CHANNEL = "capture";
    private static final int NOTE = 1;
    private static final int RATE = 44100;
    // About 93 ms: a slow device cannot keep up when it is woken for every AAC frame.
    private static final int BLOCK = 4096;

    private final Handler main = new Handler(Looper.getMainLooper());
    private Intent options;
    private MediaProjection projection;
    private FloatingControls controls;
    private VirtualDisplay display;
    private Thread worker;
    private volatile boolean running;
    private volatile boolean paused;
    private volatile boolean muted;
    private volatile boolean needKey;
    private volatile String failure;
    private volatile long startedUs;
    private volatile long pausedSinceUs;
    private final AtomicLong pausedUs = new AtomicLong();

    private MediaCodec video;
    private MediaCodec audio;
    private Sink sink;

    /** Where the encoded pictures and sound go. */
    private interface Sink {
        void format(boolean isVideo, MediaFormat format) throws IOException;

        void write(boolean isVideo, ByteBuffer data, MediaCodec.BufferInfo info) throws IOException;

        void close() throws IOException;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int id) {
        String action = intent == null ? null : intent.getAction();
        if (START.equals(action) && worker == null) {
            begin(intent);
        } else if (STOP.equals(action)) {
            stop();
        } else if (PAUSE.equals(action)) {
            pause();
        }
        if (worker == null) {
            stopSelf();
        }
        return START_NOT_STICKY;
    }

    private String text(String key, String fallback) {
        String value = options == null ? null : options.getStringExtra(key);
        return value == null || value.isEmpty() ? fallback : value;
    }

    private boolean on(String key) {
        return "1".equals(options.getStringExtra(key));
    }

    private int number(String key, int fallback) {
        try {
            return Integer.parseInt(options.getStringExtra(key));
        } catch (NumberFormatException e) {
            return fallback;
        }
    }

    private boolean streaming() {
        return "stream".equals(options.getStringExtra("mode"));
    }

    @SuppressWarnings("deprecation")
    private void begin(Intent intent) {
        options = intent;
        NotificationManager notes = getSystemService(NotificationManager.class);
        notes.createNotificationChannel(
                new NotificationChannel(CHANNEL, "PIXEL", NotificationManager.IMPORTANCE_LOW));
        try {
            // Android wants the notification up before it hands over the screen.
            if (Build.VERSION.SDK_INT >= 29) {
                int types = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION;
                if (Build.VERSION.SDK_INT >= 30) {
                    if (on("mic") || on("device")) {
                        types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE;
                    }
                    if (on("camera")) {
                        types |= ServiceInfo.FOREGROUND_SERVICE_TYPE_CAMERA;
                    }
                }
                startForeground(NOTE, notification(), types);
            } else {
                startForeground(NOTE, notification());
            }
            projection = getSystemService(MediaProjectionManager.class).getMediaProjection(
                    intent.getIntExtra("code", Activity.RESULT_CANCELED),
                    (Intent) intent.getParcelableExtra("grant"));
            projection.registerCallback(new MediaProjection.Callback() {
                @Override
                public void onStop() {
                    CaptureService.this.stop();
                }
            }, main);
        } catch (RuntimeException e) {
            report("error", String.valueOf(e.getMessage()));
            return;
        }
        running = true;
        report("starting", "");
        worker = new Thread(this::capture, "capture");
        worker.start();
    }

    private PendingIntent toService(String action) {
        return PendingIntent.getService(this, action.hashCode(),
                new Intent(this, CaptureService.class).setAction(action), PendingIntent.FLAG_IMMUTABLE);
    }

    private Notification notification() {
        Intent open = getPackageManager().getLaunchIntentForPackage(getPackageName());
        String title = streaming() ? text("streamingText", "Live") : text("recordingText", "Recording");
        Notification.Builder note = new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.presence_video_online)
                .setContentTitle(paused ? text("pausedText", "Paused") : title)
                .setOngoing(true)
                .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE));
        // A stream cannot be paused: the server would give up on it.
        if (!streaming()) {
            note.addAction(new Notification.Action.Builder(null,
                    paused ? text("resumeText", "Resume") : text("pauseText", "Pause"),
                    toService(PAUSE)).build());
        }
        note.addAction(new Notification.Action.Builder(null, text("stopText", "Stop"),
                toService(STOP)).build());
        return note.build();
    }

    private static long now() {
        return System.nanoTime() / 1000;
    }

    /** Time recorded so far, pauses left out. */
    private long elapsedUs() {
        if (startedUs == 0) {
            return 0;
        }
        long end = paused ? pausedSinceUs : now();
        return Math.max(0, end - startedUs - pausedUs.get());
    }

    private final Runnable tick = new Runnable() {
        @Override
        public void run() {
            if (!running || startedUs == 0) {
                return;
            }
            long seconds = elapsedUs() / 1_000_000;
            report(paused ? "paused" : streaming() ? "streaming" : "recording", "");
            if (controls != null) {
                controls.show(seconds, paused, muted);
            }
            main.postDelayed(this, 500);
        }
    };

    private void report(String state, String message) {
        File base = getExternalFilesDir(null);
        File dir = new File(base != null ? base : getFilesDir(), "bridge");
        dir.mkdirs();
        String body = state + "\n" + (elapsedUs() / 1_000_000) + "\n" + message.replace('\n', ' ');
        try {
            File part = new File(dir, "capture-status.part");
            Files.write(part.toPath(), body.getBytes(StandardCharsets.UTF_8));
            part.renameTo(new File(dir, "capture-status"));
        } catch (IOException ignored) {
            // The next report tries again.
        }
    }

    @Override
    public void pause() {
        main.post(() -> {
            if (!running || startedUs == 0 || streaming()) {
                return;
            }
            if (paused) {
                pausedUs.addAndGet(now() - pausedSinceUs);
                paused = false;
                needKey = true;
                Bundle sync = new Bundle();
                sync.putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0);
                video.setParameters(sync);
            } else {
                pausedSinceUs = now();
                paused = true;
            }
            getSystemService(NotificationManager.class).notify(NOTE, notification());
        });
    }

    @Override
    public void mute() {
        muted = !muted;
    }

    @Override
    public void stop() {
        running = false;
    }

    /** Runs the whole capture; ends when asked to stop or when something fails. */
    private void capture() {
        AudioRecord microphone = null;
        AudioRecord device = null;
        File file = null;
        Thread sound = null;
        try {
            if (streaming()) {
                report("connecting", "");
                sink = new StreamSink(options.getStringExtra("url"));
            } else {
                file = new File(getCacheDir(), "PIXEL-"
                        + new SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(new Date()) + ".mp4");
                sink = new FileSink(file);
            }
            int[] size = size(number("height", 720));
            Surface surface = startVideo(size[0], size[1]);
            startAudio();
            if (on("mic")) {
                microphone = microphone();
            }
            if (on("device") && Build.VERSION.SDK_INT >= 29) {
                device = playback();
            }
            if (sink instanceof StreamSink) {
                ((StreamSink) sink).describe(size[0], size[1], number("fps", 30), number("bitrate", 4500) * 1000);
            }
            DisplayMetrics metrics = metrics();
            display = projection.createVirtualDisplay("PIXEL", size[0], size[1], metrics.densityDpi,
                    DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, surface, null, main);
            startedUs = now();
            final AudioRecord a = microphone;
            final AudioRecord b = device;
            sound = new Thread(() -> listen(a, b), "sound");
            sound.start();
            main.post(() -> {
                if (on("floating") || on("camera")) {
                    controls = FloatingControls.show(this, this, on("floating"), on("camera"), on("mic"),
                            !streaming());
                }
                tick.run();
            });
            while (running) {
                drain(video, true, 10_000);
            }
        } catch (IOException | RuntimeException e) {
            failure = e.getMessage() == null ? e.toString() : e.getMessage();
        }
        running = false;
        if (sound != null) {
            try {
                sound.join(5000);
            } catch (InterruptedException ignored) {
                Thread.currentThread().interrupt();
            }
        }
        String saved = "";
        try {
            if (sink != null) {
                sink.close();
                if (file != null && file.length() > 0) {
                    saved = keep(file);
                }
            }
        } catch (IOException | RuntimeException e) {
            if (failure == null) {
                failure = e.getMessage();
            }
        }
        if (file != null) {
            file.delete();
        }
        release(microphone);
        release(device);
        final String result = saved;
        main.post(() -> finish(result));
    }

    private void finish(String saved) {
        main.removeCallbacks(tick);
        if (controls != null) {
            controls.remove();
            controls = null;
        }
        if (display != null) {
            display.release();
        }
        projection.stop();
        for (MediaCodec codec : new MediaCodec[] {video, audio}) {
            if (codec != null) {
                codec.release();
            }
        }
        report(failure != null ? "error" : "done", failure != null ? failure : saved);
        stopForeground(true);
        stopSelf();
        // The next capture starts in a clean process.
        main.postDelayed(() -> System.exit(0), 500);
    }

    private static void release(AudioRecord record) {
        if (record != null) {
            record.release();
        }
    }

    @SuppressWarnings("deprecation")
    private DisplayMetrics metrics() {
        DisplayMetrics metrics = new DisplayMetrics();
        getSystemService(WindowManager.class).getDefaultDisplay().getRealMetrics(metrics);
        return metrics;
    }

    /** The screen scaled so that its short side is {@code wanted}, in encoder-friendly sizes. */
    private int[] size(int wanted) {
        DisplayMetrics metrics = metrics();
        double shortSide = Math.min(metrics.widthPixels, metrics.heightPixels);
        double scale = Math.min(1.0, wanted / shortSide);
        return new int[] {even(metrics.widthPixels * scale), even(metrics.heightPixels * scale)};
    }

    private static int even(double value) {
        return Math.max(16, (int) Math.round(value / 8.0) * 8);
    }

    private Surface startVideo(int width, int height) throws IOException {
        MediaFormat format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height);
        format.setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface);
        format.setInteger(MediaFormat.KEY_BIT_RATE, number("bitrate", 4500) * 1000);
        format.setInteger(MediaFormat.KEY_FRAME_RATE, number("fps", 30));
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2);
        // A screen that does not move still has to produce pictures.
        format.setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 100_000);
        video = encoder(MediaFormat.MIMETYPE_VIDEO_AVC, format);
        Surface surface = video.createInputSurface();
        video.start();
        return surface;
    }

    private void startAudio() throws IOException {
        MediaFormat format = MediaFormat.createAudioFormat(MediaFormat.MIMETYPE_AUDIO_AAC, RATE, 1);
        format.setInteger(MediaFormat.KEY_AAC_PROFILE, MediaCodecInfo.CodecProfileLevel.AACObjectLC);
        format.setInteger(MediaFormat.KEY_BIT_RATE, 128_000);
        format.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, BLOCK * 4);
        audio = encoder(MediaFormat.MIMETYPE_AUDIO_AAC, format);
        audio.start();
    }

    /** A busy device can take too long to hand out an encoder, so it is asked again. */
    private static MediaCodec encoder(String type, MediaFormat format) throws IOException {
        for (int attempt = 1; ; attempt++) {
            MediaCodec codec = MediaCodec.createEncoderByType(type);
            try {
                codec.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE);
                return codec;
            } catch (IllegalStateException e) {
                codec.release();
                if (attempt == 3) {
                    throw new IOException("this device could not start its encoder", e);
                }
            }
        }
    }

    private static int buffer() {
        int least = AudioRecord.getMinBufferSize(RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT);
        // A second of room: samples lost to a hiccup would put the sound out of step.
        return Math.max(least, RATE * 2);
    }

    private static AudioRecord ready(AudioRecord record) throws IOException {
        if (record.getState() != AudioRecord.STATE_INITIALIZED) {
            record.release();
            throw new IOException("the sound source could not be opened");
        }
        record.startRecording();
        return record;
    }

    @SuppressWarnings("MissingPermission")
    private AudioRecord microphone() throws IOException {
        return ready(new AudioRecord(MediaRecorder.AudioSource.MIC, RATE, AudioFormat.CHANNEL_IN_MONO,
                AudioFormat.ENCODING_PCM_16BIT, buffer()));
    }

    /** What the device itself is playing, from applications that allow it. */
    @SuppressWarnings({"MissingPermission", "NewApi"})
    private AudioRecord playback() throws IOException {
        AudioPlaybackCaptureConfiguration config = new AudioPlaybackCaptureConfiguration.Builder(projection)
                .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                .addMatchingUsage(AudioAttributes.USAGE_GAME)
                .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                .build();
        AudioFormat format = new AudioFormat.Builder()
                .setSampleRate(RATE)
                .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .build();
        return ready(new AudioRecord.Builder()
                .setAudioFormat(format)
                .setBufferSizeInBytes(buffer())
                .setAudioPlaybackCaptureConfig(config)
                .build());
    }

    /** Mixes the sound sources into the AAC encoder; silence when there are none. */
    private void listen(AudioRecord microphone, AudioRecord device) {
        short[] mix = new short[BLOCK];
        short[] other = new short[BLOCK];
        float micGain = number("micVolume", 100) / 100f;
        float deviceGain = number("deviceVolume", 100) / 100f;
        long begun = now();
        long samples = 0;
        try {
            while (running) {
                int[] sum = new int[BLOCK];
                if (microphone != null) {
                    int n = microphone.read(mix, 0, BLOCK);
                    for (int i = 0; i < n && !muted; i++) {
                        sum[i] += (int) (mix[i] * micGain);
                    }
                }
                if (device != null) {
                    int n = device.read(other, 0, BLOCK);
                    for (int i = 0; i < n; i++) {
                        sum[i] += (int) (other[i] * deviceGain);
                    }
                }
                if (microphone == null && device == null) {
                    long due = begun + (samples + BLOCK) * 1_000_000 / RATE;
                    long wait = (due - now()) / 1000;
                    if (wait > 0) {
                        Thread.sleep(wait);
                    }
                }
                // Sound lost in a long stall leaves a gap, not a shift against the picture.
                long late = now() - (begun + samples * 1_000_000 / RATE);
                if (late > 2_000_000) {
                    samples += (late - 1_000_000) * RATE / 1_000_000;
                }
                long time = begun + samples * 1_000_000 / RATE;
                samples += BLOCK;
                int input = -1;
                while (running && (input = audio.dequeueInputBuffer(10_000)) < 0) {
                    drain(audio, false, 0);
                }
                if (input >= 0) {
                    ByteBuffer into = audio.getInputBuffer(input);
                    into.clear();
                    into.order(java.nio.ByteOrder.nativeOrder());
                    for (int value : sum) {
                        into.putShort((short) Math.max(Short.MIN_VALUE, Math.min(Short.MAX_VALUE, value)));
                    }
                    audio.queueInputBuffer(input, 0, BLOCK * 2, time, 0);
                }
                drain(audio, false, 0);
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (IOException | RuntimeException e) {
            // After a stop the encoder and the file are going away: that is expected.
            if (running) {
                failure = e.getMessage() == null ? e.toString() : e.getMessage();
                running = false;
            }
        }
    }

    private void drain(MediaCodec codec, boolean isVideo, long waitUs) throws IOException {
        MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
        while (true) {
            int index = codec.dequeueOutputBuffer(info, waitUs);
            if (index == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                sink.format(isVideo, codec.getOutputFormat());
                continue;
            }
            if (index < 0) {
                return;
            }
            boolean config = (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0;
            boolean key = (info.flags & MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0;
            long time = info.presentationTimeUs - startedUs - pausedUs.get();
            if (!config && info.size > 0 && !paused && time >= 0 && !(isVideo && needKey && !key)) {
                if (isVideo) {
                    needKey = false;
                }
                info.presentationTimeUs = time;
                ByteBuffer data = codec.getOutputBuffer(index);
                data.position(info.offset);
                data.limit(info.offset + info.size);
                sink.write(isVideo, data, info);
            }
            codec.releaseOutputBuffer(index, false);
        }
    }

    /** Puts a finished recording in the gallery, under Movies/PIXEL. */
    private String keep(File file) throws IOException {
        if (Build.VERSION.SDK_INT < 29) {
            File movies = getExternalFilesDir(Environment.DIRECTORY_MOVIES);
            File target = new File(movies, file.getName());
            Files.copy(file.toPath(), target.toPath());
            return target.getPath();
        }
        ContentValues values = new ContentValues();
        values.put(MediaStore.Video.Media.DISPLAY_NAME, file.getName());
        values.put(MediaStore.Video.Media.MIME_TYPE, "video/mp4");
        values.put(MediaStore.Video.Media.RELATIVE_PATH, Environment.DIRECTORY_MOVIES + "/PIXEL");
        Uri uri = getContentResolver().insert(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, values);
        if (uri == null) {
            throw new IOException("the gallery refused the recording");
        }
        try (InputStream in = new FileInputStream(file);
                OutputStream out = getContentResolver().openOutputStream(uri)) {
            byte[] block = new byte[1 << 16];
            for (int n = in.read(block); n > 0; n = in.read(block)) {
                out.write(block, 0, n);
            }
        } catch (IOException e) {
            getContentResolver().delete(uri, null, null);
            throw e;
        }
        return Environment.DIRECTORY_MOVIES + "/PIXEL/" + file.getName();
    }

    /** An MP4 file; it can only start once both encoders have said what they produce. */
    private static final class FileSink implements Sink {
        private final MediaMuxer muxer;
        private int videoTrack = -1;
        private int audioTrack = -1;
        private boolean started;
        private boolean wrote;
        private boolean closed;

        FileSink(File file) throws IOException {
            muxer = new MediaMuxer(file.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4);
        }

        @Override
        public synchronized void format(boolean isVideo, MediaFormat format) {
            if (closed) {
                return;
            }
            if (isVideo) {
                videoTrack = muxer.addTrack(format);
            } else {
                audioTrack = muxer.addTrack(format);
            }
            if (videoTrack >= 0 && audioTrack >= 0) {
                muxer.start();
                started = true;
            }
        }

        @Override
        public synchronized void write(boolean isVideo, ByteBuffer data, MediaCodec.BufferInfo info) {
            if (started && !closed) {
                muxer.writeSampleData(isVideo ? videoTrack : audioTrack, data, info);
                wrote = true;
            }
        }

        @Override
        public synchronized void close() {
            closed = true;
            if (started && wrote) {
                muxer.stop();
            }
            muxer.release();
        }
    }

    /** An RTMP server. Sending happens apart, so a slow network never stalls the encoders. */
    private static final class StreamSink implements Sink {
        private static final int BACKLOG = 4 << 20;

        private static final class Packet {
            boolean video;
            boolean key;
            long time;
            byte[] data;
        }

        private final Rtmp rtmp;
        private final LinkedBlockingQueue<Packet> queue = new LinkedBlockingQueue<>();
        private final AtomicLong waiting = new AtomicLong();
        private final Thread sender;
        private volatile IOException failed;
        private volatile boolean open = true;
        private boolean skipping;

        StreamSink(String url) throws IOException {
            rtmp = new Rtmp(url);
            sender = new Thread(this::send, "rtmp-send");
            sender.start();
        }

        void describe(int width, int height, int fps, int bitrate) throws IOException {
            rtmp.metadata(width, height, fps, bitrate, RATE, 1);
        }

        private static byte[] bytes(ByteBuffer buffer) {
            byte[] data = new byte[buffer.remaining()];
            buffer.duplicate().get(data);
            return data;
        }

        @Override
        public synchronized void format(boolean isVideo, MediaFormat format) throws IOException {
            if (isVideo) {
                rtmp.videoConfig(bytes(format.getByteBuffer("csd-0")), bytes(format.getByteBuffer("csd-1")));
            } else {
                rtmp.audioConfig(bytes(format.getByteBuffer("csd-0")));
            }
        }

        @Override
        public synchronized void write(boolean isVideo, ByteBuffer data, MediaCodec.BufferInfo info)
                throws IOException {
            if (failed != null) {
                throw failed;
            }
            boolean key = (info.flags & MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0;
            if (isVideo) {
                // Behind: leave pictures out until the next one that stands alone.
                if (waiting.get() > BACKLOG) {
                    skipping = true;
                }
                if (skipping && !(key && waiting.get() < BACKLOG / 2)) {
                    return;
                }
                skipping = false;
            }
            Packet packet = new Packet();
            packet.video = isVideo;
            packet.key = key;
            packet.time = info.presentationTimeUs / 1000;
            packet.data = bytes(data);
            waiting.addAndGet(packet.data.length);
            queue.add(packet);
        }

        private void send() {
            try {
                while (open || !queue.isEmpty()) {
                    Packet packet = queue.poll(100, TimeUnit.MILLISECONDS);
                    if (packet == null) {
                        continue;
                    }
                    waiting.addAndGet(-packet.data.length);
                    if (packet.video) {
                        rtmp.video(packet.data, packet.key, packet.time);
                    } else {
                        rtmp.audio(packet.data, packet.time);
                    }
                }
            } catch (IOException e) {
                failed = e;
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }

        @Override
        public void close() {
            open = false;
            try {
                sender.join(3000);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
            rtmp.close();
        }
    }
}
