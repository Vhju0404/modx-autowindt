package nrojvm.host;

import java.awt.Graphics2D;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.OutputStream;
import java.io.PrintStream;
import java.lang.reflect.Method;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import javax.imageio.IIOImage;
import javax.imageio.ImageIO;
import javax.imageio.ImageWriteParam;
import javax.imageio.ImageWriter;
import javax.imageio.stream.MemoryCacheImageOutputStream;
import nrojvm.bridge.Client;
import nrojvm.bridge.Host;

public final class RunnerAccount implements Host {
    public static final Map<ThreadGroup, RunnerAccount> GROUPS = new ConcurrentHashMap<>();
    private static volatile boolean routerInstalled = false;

    static {
        ImageIO.setUseCache(false);
    }

    public static synchronized void installLogRouter() {
        if (routerInstalled) return;
        routerInstalled = true;
        System.setOut(routeStream(System.out, ""));
        System.setErr(routeStream(System.err, "! "));
    }

    private static PrintStream routeStream(final PrintStream orig, final String tag) {
        OutputStream out = new OutputStream() {
            private final ThreadLocal<ByteArrayOutputStream> buf = ThreadLocal.withInitial(() -> new ByteArrayOutputStream(160));
            @Override
            public void write(int b) {
                ByteArrayOutputStream baos = buf.get();
                if (b == '\n') {
                    flushBuf(baos);
                } else if (b != '\r') {
                    baos.write(b);
                    if (baos.size() > 8192) flushBuf(baos);
                }
            }
            @Override
            public void write(byte[] b, int off, int len) {
                for (int i = 0; i < len; i++) write(b[off + i]);
            }
            private void flushBuf(ByteArrayOutputStream baos) {
                String line = new String(baos.toByteArray(), StandardCharsets.UTF_8);
                baos.reset();
                RunnerAccount acc = findCurrentAccount();
                if (acc != null) acc.gameLine(tag.isEmpty() ? line : (tag + line));
                else orig.println(line);
            }
        };
        try {
            return new PrintStream(out, true, "UTF-8");
        } catch (Exception e) {
            return new PrintStream(out, true);
        }
    }

    private static RunnerAccount findCurrentAccount() {
        ThreadGroup g = Thread.currentThread().getThreadGroup();
        while (g != null) {
            RunnerAccount a = GROUPS.get(g);
            if (a != null) return a;
            g = g.getParent();
        }
        return null;
    }

    public final String id;
    public final File dataDir;
    public final File sharedDir;
    public final Map<String, String> props = new ConcurrentHashMap<>();
    public volatile String proxy = "";
    public volatile boolean visible = false;
    public volatile boolean sleeping = true;
    public volatile long viewedUntil = 0L;
    public volatile int width;
    public volatile int height;
    public volatile BufferedImage lastFrame;
    public final Object frameLock = new Object();
    public volatile long frameSerial = 0L;
    public volatile byte[] cachedJpeg;
    public volatile long cachedJpegSerial = -1L;
    public volatile Client client;
    public volatile String exitReason;
    public volatile long startedAt;
    public GameLoader loader;
    public ThreadGroup group;
    public final AccLog alog;

    public RunnerAccount(String id, File dataDir, File sharedDir, int width, int height) {
        this.id = id;
        this.dataDir = dataDir;
        this.sharedDir = sharedDir;
        this.width = width;
        this.height = height;
        dataDir.mkdirs();
        this.alog = AccLog.of(dataDir);
    }

    public void start(URL[] urls, String midletClass) throws Exception {
        this.loader = new GameLoader(urls, RunnerAccount.class.getClassLoader());
        this.group = new ThreadGroup("acc-" + this.id);
        GROUPS.put(this.group, this);
        Class<?> rtClass = this.loader.loadClass("nrojvm.shim.Rt");
        Method startMethod = rtClass.getMethod("start", Host.class, String.class);
        this.startedAt = System.currentTimeMillis();
        this.exitReason = null;
        final Exception[] err = new Exception[1];
        Thread t = new Thread(this.group, () -> {
            try {
                this.client = (Client) startMethod.invoke(null, this, midletClass);
            } catch (Exception e) {
                err[0] = e;
            }
        }, "start-" + this.id);
        t.start();
        t.join();
        if (err[0] != null) {
            GROUPS.remove(this.group);
            throw err[0];
        }
    }

    public boolean alive() {
        return this.client != null && this.exitReason == null;
    }

    public void stop() {
        this.viewedUntil = 0L;
        dropFrame();
        final Client c = this.client;
        final ThreadGroup g = this.group;
        Thread stopper = new Thread(() -> {
            if (c != null) {
                try {
                    c.call("cmd", new String[]{"logout"});
                    Thread.sleep(600L);
                } catch (Throwable ignored) {}
                try {
                    c.stop();
                    Thread.sleep(1500L);
                } catch (Throwable ignored) {}
            }
            if (g != null) {
                try { g.interrupt(); } catch (Throwable ignored) {}
                GROUPS.remove(g);
            }
            nrojvm.bridge.Mem.trimSoon(500L);
        }, "nrojvm-stop-" + this.id);
        stopper.setDaemon(true);
        stopper.start();
    }

    public void gameLine(String msg) {
        String ts = new SimpleDateFormat("HH:mm:ss.SSS").format(new Date());
        this.alog.add(ts + " " + msg);
    }

    @Override
    public String id() { return this.id; }

    @Override
    public File dataDir() { return this.dataDir; }

    @Override
    public File sharedDir() { return this.sharedDir; }

    @Override
    public boolean isSharedStore(String storeName) {
        String s = this.props.get("nrojvm.sharedStores");
        if (s == null || s.isEmpty() || this.sharedDir == null) return false;
        for (String pat : s.split(",")) {
            pat = pat.trim();
            if (pat.isEmpty()) continue;
            if (pat.endsWith("*")) {
                if (storeName.startsWith(pat.substring(0, pat.length() - 1))) return true;
            } else if (storeName.equals(pat)) {
                return true;
            }
        }
        return false;
    }

    @Override
    public String property(String key) { return this.props.get(key); }

    @Override
    public String proxy() { return this.proxy; }

    @Override
    public boolean visible() {
        if (System.currentTimeMillis() < this.viewedUntil) return true;
        if (this.sleeping) return false;
        return this.visible;
    }

    @Override
    public int screenWidth() { return this.width; }

    @Override
    public int screenHeight() { return this.height; }

    public void dropFrame() {
        if (this.lastFrame == null || visible()) return;
        synchronized (this.frameLock) {
            if (!visible()) {
                this.lastFrame = null;
                this.cachedJpeg = null;
            }
        }
    }

    @Override
    public void present(BufferedImage img) {
        if (img == null) return;
        if (img.getWidth() > 0 && img.getHeight() > 0) {
            this.width = img.getWidth();
            this.height = img.getHeight();
        }
        if (!visible()) {
            dropFrame();
            return;
        }
        synchronized (this.frameLock) {
            BufferedImage dst = this.lastFrame;
            if (dst == null || dst.getWidth() != img.getWidth() || dst.getHeight() != img.getHeight()) {
                dst = new BufferedImage(img.getWidth(), img.getHeight(), BufferedImage.TYPE_INT_RGB);
                this.lastFrame = dst;
            }
            Graphics2D g = dst.createGraphics();
            g.drawImage(img, 0, 0, null);
            g.dispose();
            this.cachedJpeg = null;
            this.frameSerial++;
            this.frameLock.notifyAll();
        }
    }

    public byte[] jpegBytes(float quality) {
        this.viewedUntil = System.currentTimeMillis() + 3000L;
        if (this.lastFrame == null) {
            Client c = this.client;
            if (c != null) {
                try { c.refresh(); } catch (Throwable ignored) {}
            }
            synchronized (this.frameLock) {
                long deadline = System.currentTimeMillis() + 350L;
                while (this.lastFrame == null && System.currentTimeMillis() < deadline) {
                    try { this.frameLock.wait(50L); } catch (InterruptedException e) { break; }
                }
            }
        }
        BufferedImage snap;
        long ser;
        synchronized (this.frameLock) {
            if (this.lastFrame == null) return null;
            ser = this.frameSerial;
            if (this.cachedJpeg != null && this.cachedJpegSerial == ser) {
                return this.cachedJpeg;
            }
            BufferedImage src = this.lastFrame;
            snap = new BufferedImage(src.getWidth(), src.getHeight(), BufferedImage.TYPE_INT_RGB);
            Graphics2D g = snap.createGraphics();
            g.drawImage(src, 0, 0, null);
            g.dispose();
        }
        try {
            ByteArrayOutputStream baos = new ByteArrayOutputStream(16384);
            ImageWriter writer = ImageIO.getImageWritersByFormatName("jpeg").next();
            ImageWriteParam param = writer.getDefaultWriteParam();
            param.setCompressionMode(ImageWriteParam.MODE_EXPLICIT);
            param.setCompressionQuality(quality);
            MemoryCacheImageOutputStream mos = new MemoryCacheImageOutputStream(baos);
            writer.setOutput(mos);
            writer.write(null, new IIOImage(snap, null, null), param);
            mos.close();
            writer.dispose();
            byte[] out = baos.toByteArray();
            synchronized (this.frameLock) {
                this.cachedJpeg = out;
                this.cachedJpegSerial = ser;
            }
            return out;
        } catch (Exception e) {
            return null;
        }
    }

    @Override
    public boolean platformRequest(String url) {
        log("platformRequest " + url);
        return false;
    }

    @Override
    public void exited(String reason) {
        this.exitReason = reason;
        log("exited: " + reason);
    }

    @Override
    public void log(String msg) {
        String ts = new SimpleDateFormat("HH:mm:ss.SSS").format(new Date());
        String line = ts + " [" + this.id + "] " + msg;
        this.alog.add(line);
    }

    public String recentLog() { return this.alog.text(); }
}
