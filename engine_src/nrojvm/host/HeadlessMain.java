package nrojvm.host;

import java.io.File;
import java.net.URL;
import javax.imageio.ImageIO;
import nrojvm.bridge.Mem;

public final class HeadlessMain {
    private HeadlessMain() {}

    public static void main(String[] args) throws Exception {
        String jarPath = "lib/nro.jar";
        String shimPath = "lib/shim.jar";
        String dataPath = "data";
        int port = 20286;
        int goPort = 20285;
        int w = 320;
        int h = 360;

        for (int i = 0; i < args.length; i++) {
            String a = args[i];
            if ("--jar".equals(a) && i + 1 < args.length) jarPath = args[++i];
            else if ("--shim".equals(a) && i + 1 < args.length) shimPath = args[++i];
            else if ("--data".equals(a) && i + 1 < args.length) dataPath = args[++i];
            else if ("--port".equals(a) && i + 1 < args.length) port = Integer.parseInt(args[++i]);
            else if ("--go-port".equals(a) && i + 1 < args.length) goPort = Integer.parseInt(args[++i]);
            else if ("--size".equals(a) && i + 1 < args.length) {
                String[] p = args[++i].split("x");
                if (p.length == 2) {
                    w = Integer.parseInt(p[0]);
                    h = Integer.parseInt(p[1]);
                }
            }
        }

        System.setProperty("java.awt.headless", "true");
        System.setProperty("microedition.platform", "J2ME-PC");
        System.setProperty("microedition.configuration", "CLDC-1.1");
        System.setProperty("microedition.profiles", "MIDP-2.0");
        System.setProperty("microedition.locale", "vi-VN");
        ImageIO.setUseCache(false);
        RunnerAccount.installLogRouter();
        Mem.start();
        GameLoader.loadModCode();

        File nroFile = new File(jarPath).getAbsoluteFile();
        File shimFile = new File(shimPath).getAbsoluteFile();
        File dataDir = new File(dataPath).getAbsoluteFile();
        URL[] urls = new URL[]{shimFile.toURI().toURL(), nroFile.toURI().toURL()};

        RunnerEngine engine = new RunnerEngine(dataDir, urls, "main.GameMidlet", w, h, goPort);
        RunnerServer server = new RunnerServer(engine, port);
        Runtime.getRuntime().addShutdownHook(new Thread(engine::shutdown, "windt-shutdown"));
        server.start();
        System.out.println("[ModX-HTeam AutoWinDT Runner] Listening on 127.0.0.1:" + port);

        Thread.currentThread().join();
    }
}
