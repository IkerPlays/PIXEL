package studio.iker.pixel;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.URI;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Random;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.SSLSocketFactory;

/**
 * Publishes H.264 video and AAC sound to an RTMP or RTMPS server. It has nothing of
 * Android in it, so it can be tried on any computer with Java.
 */
public final class Rtmp {
    public static final int AUDIO = 8;
    public static final int VIDEO = 9;
    private static final int DATA = 18;
    private static final int COMMAND = 20;
    private static final int CHUNK = 4096;
    private static final int LIMIT = 1 << 20;

    private final Socket socket;
    private final DataInputStream in;
    private final DataOutputStream out;
    private int stream;
    private Thread reader;
    private volatile IOException failure;
    private volatile boolean closed;

    private int readChunk = 128;
    private long received;
    private long acknowledged;
    private long window = 2500000;
    private final Map<Integer, Incoming> incoming = new HashMap<>();

    /** A message being put together from its chunks. */
    private static final class Incoming {
        int length;
        int type;
        boolean extended;
        final ByteArrayOutputStream data = new ByteArrayOutputStream();
    }

    private static final class Message {
        final int type;
        final byte[] data;

        Message(int type, byte[] data) {
            this.type = type;
            this.data = data;
        }
    }

    /** Connects and asks to publish. {@code url} is the server followed by the stream key. */
    public Rtmp(String url) throws IOException {
        URI uri;
        try {
            uri = URI.create(url);
        } catch (IllegalArgumentException e) {
            // The address holds the key, so it is left out of the message.
            throw new IOException("the server address is not valid");
        }
        boolean secure = "rtmps".equals(uri.getScheme());
        String path = url.substring(url.indexOf("://") + 3);
        int slash = path.indexOf('/');
        int last = path.lastIndexOf('/');
        if (uri.getHost() == null || slash < 0 || last <= slash || last == path.length() - 1) {
            throw new IOException("the server address needs an application and a stream key");
        }
        String app = path.substring(slash + 1, last);
        String key = path.substring(last + 1);
        int port = uri.getPort() >= 0 ? uri.getPort() : secure ? 443 : 1935;
        String tcUrl = uri.getScheme() + "://" + path.substring(0, last);

        Socket plain = new Socket();
        plain.connect(new InetSocketAddress(uri.getHost(), port), 15000);
        plain.setSoTimeout(15000);
        plain.setTcpNoDelay(true);
        if (secure) {
            SSLSocket tls = (SSLSocket) ((SSLSocketFactory) SSLSocketFactory.getDefault())
                    .createSocket(plain, uri.getHost(), port, true);
            // Java only checks the certificate's name when told which rules to use.
            SSLParameters rules = tls.getSSLParameters();
            rules.setEndpointIdentificationAlgorithm("HTTPS");
            tls.setSSLParameters(rules);
            tls.startHandshake();
            socket = tls;
        } else {
            socket = plain;
        }
        in = new DataInputStream(new BufferedInputStream(socket.getInputStream()));
        out = new DataOutputStream(new BufferedOutputStream(socket.getOutputStream(), 1 << 16));
        try {
            handshake();
            publish(app, key, tcUrl);
        } catch (IOException e) {
            close();
            throw e;
        }
        socket.setSoTimeout(0);
        reader = new Thread(this::drain, "rtmp-read");
        reader.setDaemon(true);
        reader.start();
    }

    private void handshake() throws IOException {
        byte[] hello = new byte[1536];
        new Random().nextBytes(hello);
        for (int i = 0; i < 8; i++) {
            hello[i] = 0;
        }
        out.write(3);
        out.write(hello);
        out.flush();
        if (in.readUnsignedByte() != 3) {
            throw new IOException("this is not an RTMP server");
        }
        byte[] theirs = new byte[1536];
        in.readFully(theirs);
        out.write(theirs);
        out.flush();
        in.readFully(new byte[1536]);
    }

    private void publish(String app, String key, String tcUrl) throws IOException {
        send(2, 1, 0, 0, number4(CHUNK));
        Map<String, Object> properties = new LinkedHashMap<>();
        properties.put("app", app);
        properties.put("type", "nonprivate");
        properties.put("flashVer", "FMLE/3.0 (compatible; PIXEL)");
        properties.put("tcUrl", tcUrl);
        command(0, "connect", 1, properties);
        out.flush();
        reply(1);
        command(0, "releaseStream", 2, null, key);
        command(0, "FCPublish", 3, null, key);
        command(0, "createStream", 4, (Object) null);
        out.flush();
        List<Object> created = reply(4);
        if (created.size() < 4 || !(created.get(3) instanceof Double)) {
            throw new IOException("the server did not open a stream");
        }
        stream = ((Double) created.get(3)).intValue();
        command(stream, "publish", 5, null, key, "live");
        out.flush();
        while (true) {
            List<Object> answer = read();
            if (answer == null || !"onStatus".equals(answer.get(0))) {
                continue;
            }
            String code = field(answer, "code");
            if ("NetStream.Publish.Start".equals(code)) {
                return;
            }
            if ("error".equals(field(answer, "level"))) {
                throw new IOException("the server refused the stream: " + code);
            }
        }
    }

    private static String field(List<Object> command, String name) {
        for (Object value : command) {
            if (value instanceof Map && ((Map<?, ?>) value).get(name) != null) {
                return String.valueOf(((Map<?, ?>) value).get(name));
            }
        }
        return "";
    }

    private List<Object> reply(int transaction) throws IOException {
        while (true) {
            List<Object> answer = read();
            if (answer == null || answer.size() < 2 || !(answer.get(1) instanceof Double)
                    || ((Double) answer.get(1)).intValue() != transaction) {
                continue;
            }
            if ("_result".equals(answer.get(0))) {
                return answer;
            }
            if ("_error".equals(answer.get(0))) {
                throw new IOException("the server refused the connection: " + field(answer, "description"));
            }
        }
    }

    /** Reads one message; returns it if it is a command, else handles it and returns null. */
    private List<Object> read() throws IOException {
        Message message = message();
        switch (message.type) {
            case 1:
                if (message.data.length >= 4) {
                    readChunk = Math.max(1, Math.min(LIMIT, ByteBuffer.wrap(message.data).getInt()));
                }
                return null;
            case 4:
                // A ping: answer it, or the server hangs up.
                if (message.data.length >= 6 && message.data[1] == 6) {
                    byte[] pong = message.data.clone();
                    pong[1] = 7;
                    synchronized (out) {
                        send(2, 4, 0, 0, pong);
                        out.flush();
                    }
                }
                return null;
            case 5:
                if (message.data.length >= 4) {
                    window = Math.max(1, ByteBuffer.wrap(message.data).getInt());
                }
                return null;
            case COMMAND:
                List<Object> values = Amf.read(ByteBuffer.wrap(message.data));
                return values.isEmpty() ? null : values;
            default:
                return null;
        }
    }

    private int octet() throws IOException {
        received++;
        return in.readUnsignedByte();
    }

    private int number(int bytes) throws IOException {
        int value = 0;
        for (int i = 0; i < bytes; i++) {
            value = value << 8 | octet();
        }
        return value;
    }

    private Message message() throws IOException {
        while (true) {
            int first = octet();
            int format = first >> 6;
            int id = first & 63;
            if (id == 0) {
                id = 64 + octet();
            } else if (id == 1) {
                id = 64 + octet() + (octet() << 8);
            }
            Incoming message = incoming.get(id);
            if (message == null) {
                message = new Incoming();
                incoming.put(id, message);
            }
            int time = 0;
            if (format < 3) {
                time = number(3);
                if (format < 2) {
                    message.length = number(3);
                    message.type = octet();
                }
                if (format == 0) {
                    number(4);
                }
                message.extended = time == 0xFFFFFF;
            }
            if (message.extended) {
                number(4);
            }
            if (message.length > LIMIT) {
                throw new IOException("the server sent a message that is too large");
            }
            int size = Math.max(0, Math.min(readChunk, message.length - message.data.size()));
            byte[] part = new byte[size];
            in.readFully(part);
            received += size;
            message.data.write(part);
            if (received - acknowledged >= window) {
                acknowledged = received;
                synchronized (out) {
                    send(2, 3, 0, 0, number4((int) received));
                    out.flush();
                }
            }
            if (message.data.size() >= message.length) {
                Message whole = new Message(message.type, message.data.toByteArray());
                message.data.reset();
                return whole;
            }
        }
    }

    private void drain() {
        try {
            while (!closed) {
                List<Object> answer = read();
                if (answer != null && "onStatus".equals(answer.get(0))
                        && "error".equals(field(answer, "level"))) {
                    throw new IOException("the server ended the stream: " + field(answer, "code"));
                }
            }
        } catch (IOException e) {
            if (!closed) {
                failure = e;
            }
        }
    }

    private void command(int messageStream, String name, int transaction, Object... values) throws IOException {
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        Amf.write(body, name);
        Amf.write(body, (double) transaction);
        for (Object value : values) {
            Amf.write(body, value);
        }
        send(3, COMMAND, messageStream, 0, body.toByteArray());
    }

    /** One message, always with a full header so that nothing depends on the one before. */
    private void send(int chunkStream, int type, int messageStream, long time, byte[] data) throws IOException {
        int stamp = (int) Math.min(time & 0xFFFFFFFFL, 0xFFFFFF);
        boolean extended = stamp == 0xFFFFFF;
        out.write(chunkStream);
        out.write(stamp >> 16);
        out.write(stamp >> 8);
        out.write(stamp);
        out.write(data.length >> 16);
        out.write(data.length >> 8);
        out.write(data.length);
        out.write(type);
        // The stream number is the only little-endian field of the protocol.
        out.write(messageStream);
        out.write(messageStream >> 8);
        out.write(messageStream >> 16);
        out.write(messageStream >> 24);
        if (extended) {
            out.writeInt((int) time);
        }
        for (int at = 0; at < data.length; at += CHUNK) {
            if (at > 0) {
                out.write(0xC0 | chunkStream);
                if (extended) {
                    out.writeInt((int) time);
                }
            }
            out.write(data, at, Math.min(CHUNK, data.length - at));
        }
    }

    private void check() throws IOException {
        IOException e = failure;
        if (e != null) {
            throw e;
        }
    }

    private void media(int chunkStream, int type, long time, byte[] data) throws IOException {
        check();
        synchronized (out) {
            send(chunkStream, type, stream, time, data);
            out.flush();
        }
    }

    /** Describes the pictures and sound that follow. */
    public void metadata(int width, int height, int fps, int videoBitrate, int rate, int channels)
            throws IOException {
        Map<String, Object> about = new LinkedHashMap<>();
        about.put("width", (double) width);
        about.put("height", (double) height);
        about.put("framerate", (double) fps);
        about.put("videocodecid", 7.0);
        about.put("videodatarate", videoBitrate / 1000.0);
        about.put("audiocodecid", 10.0);
        about.put("audiosamplerate", (double) rate);
        about.put("stereo", channels > 1);
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        Amf.write(body, "@setDataFrame");
        Amf.write(body, "onMetaData");
        Amf.write(body, about);
        media(5, DATA, 0, body.toByteArray());
    }

    /** The H.264 parameter sets, as the encoder gives them: with start codes. */
    public void videoConfig(byte[] sps, byte[] pps) throws IOException {
        byte[] s = nals(sps).get(0);
        byte[] p = nals(pps).get(0);
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        body.write(new byte[] {0x17, 0, 0, 0, 0, 1, s[1], s[2], s[3], (byte) 0xFF, (byte) 0xE1});
        body.write(s.length >> 8);
        body.write(s.length);
        body.write(s);
        body.write(1);
        body.write(p.length >> 8);
        body.write(p.length);
        body.write(p);
        media(6, VIDEO, 0, body.toByteArray());
    }

    /** One picture with start codes; {@code time} is in milliseconds. */
    public void video(byte[] annexB, boolean key, long time) throws IOException {
        ByteArrayOutputStream body = new ByteArrayOutputStream(annexB.length + 16);
        body.write(key ? 0x17 : 0x27);
        body.write(new byte[] {1, 0, 0, 0});
        for (byte[] nal : nals(annexB)) {
            body.write(number4(nal.length));
            body.write(nal);
        }
        media(6, VIDEO, time, body.toByteArray());
    }

    /** The AAC AudioSpecificConfig. */
    public void audioConfig(byte[] config) throws IOException {
        audioTag(0, config, 0);
    }

    /** One AAC frame without an ADTS header. */
    public void audio(byte[] frame, long time) throws IOException {
        audioTag(1, frame, time);
    }

    private void audioTag(int kind, byte[] data, long time) throws IOException {
        byte[] body = new byte[data.length + 2];
        body[0] = (byte) 0xAF;
        body[1] = (byte) kind;
        System.arraycopy(data, 0, body, 2, data.length);
        media(4, AUDIO, time, body);
    }

    /** Splits an Annex B buffer at its start codes. */
    static List<byte[]> nals(byte[] data) {
        List<byte[]> found = new ArrayList<>();
        int start = -1;
        for (int i = 0; i + 2 < data.length; i++) {
            if (data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1) {
                if (start >= 0) {
                    int end = i > start && data[i - 1] == 0 ? i - 1 : i;
                    found.add(java.util.Arrays.copyOfRange(data, start, end));
                }
                start = i + 3;
                i += 2;
            }
        }
        if (start < 0) {
            found.add(data);
        } else {
            found.add(java.util.Arrays.copyOfRange(data, start, data.length));
        }
        return found;
    }

    private static byte[] number4(int value) {
        return ByteBuffer.allocate(4).putInt(value).array();
    }

    public void close() {
        closed = true;
        try {
            if (stream != 0 && failure == null) {
                synchronized (out) {
                    command(0, "deleteStream", 6, null, (double) stream);
                    out.flush();
                }
                // Lets the server read everything before the connection goes away.
                if (!(socket instanceof SSLSocket)) {
                    socket.shutdownOutput();
                }
                if (reader != null) {
                    reader.join(500);
                }
            }
        } catch (IOException ignored) {
            // Already gone.
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
        try {
            socket.close();
        } catch (IOException ignored) {
            // Nothing left to do with it.
        }
    }

    /** The few value types of AMF0 that publishing needs. */
    private static final class Amf {
        static void write(ByteArrayOutputStream out, Object value) throws IOException {
            DataOutputStream data = new DataOutputStream(out);
            if (value == null) {
                data.write(5);
            } else if (value instanceof Double) {
                data.write(0);
                data.writeDouble((Double) value);
            } else if (value instanceof Boolean) {
                data.write(1);
                data.write((Boolean) value ? 1 : 0);
            } else if (value instanceof Map) {
                data.write(3);
                for (Map.Entry<?, ?> entry : ((Map<?, ?>) value).entrySet()) {
                    text(data, String.valueOf(entry.getKey()));
                    write(out, entry.getValue());
                }
                data.write(new byte[] {0, 0, 9});
            } else {
                data.write(2);
                text(data, String.valueOf(value));
            }
        }

        private static void text(DataOutputStream out, String value) throws IOException {
            byte[] bytes = value.getBytes(StandardCharsets.UTF_8);
            out.writeShort(bytes.length);
            out.write(bytes);
        }

        static List<Object> read(ByteBuffer in) throws IOException {
            List<Object> values = new ArrayList<>();
            try {
                while (in.hasRemaining()) {
                    values.add(value(in, 0));
                }
            } catch (RuntimeException e) {
                throw new IOException("the server sent something unreadable");
            }
            return values;
        }

        private static Object value(ByteBuffer in, int depth) throws IOException {
            if (depth > 8) {
                throw new IOException("the server sent something unreadable");
            }
            int kind = in.get() & 0xFF;
            switch (kind) {
                case 0:
                    return in.getDouble();
                case 1:
                    return in.get() != 0;
                case 2:
                    return string(in);
                case 3:
                    return object(in, depth);
                case 5:
                case 6:
                    return null;
                case 8:
                    in.getInt();
                    return object(in, depth);
                default:
                    throw new IOException("the server sent something unreadable");
            }
        }

        private static Map<String, Object> object(ByteBuffer in, int depth) throws IOException {
            Map<String, Object> fields = new LinkedHashMap<>();
            while (true) {
                String name = string(in);
                if (name.isEmpty() && in.get(in.position()) == 9) {
                    in.get();
                    return fields;
                }
                fields.put(name, value(in, depth + 1));
            }
        }

        private static String string(ByteBuffer in) {
            byte[] bytes = new byte[in.getShort() & 0xFFFF];
            in.get(bytes);
            return new String(bytes, StandardCharsets.UTF_8);
        }
    }
}
