package space.wavedot.riir;

import android.media.audiofx.Visualizer;
import android.webkit.WebView;

final class PlaybackColors {
    private static boolean visible, enabled;
    private static int session, generation;
    private static Visualizer meter;

    static void visible(boolean value) {
        visible = value;
        update();
    }

    static void enable(boolean value) {
        enabled = value;
        update();
    }

    static void track(int id, int audioSession) {
        generation = id;
        session = audioSession;
        update();
    }

    private static void send(double level) {
        WebView web = PlaybackService.player.get();
        if (web != null) web.evaluateJavascript("window.androidBass?.(" + generation + "," + level + ")", null);
    }

    private static void release() {
        Visualizer old = meter;
        meter = null;
        if (old != null) {
            try { old.release(); } catch (RuntimeException ignored) {}
        }
    }

    private static void update() {
        release();
        if (!visible || !enabled || session <= 0) return;
        try {
            meter = new Visualizer(session);
            int size = Visualizer.getCaptureSizeRange()[1];
            if (meter.setCaptureSize(size) != Visualizer.SUCCESS
                    || meter.setDataCaptureListener(listener, Math.min(20000, Visualizer.getMaxCaptureRate()),
                        false, true) != Visualizer.SUCCESS
                    || meter.setEnabled(true) != Visualizer.SUCCESS) {
                release();
                send(-1);
            }
        } catch (RuntimeException | LinkageError e) {
            release();
            send(-1);
        }
    }

    private static final Visualizer.OnDataCaptureListener listener = new Visualizer.OnDataCaptureListener() {
        @Override public void onWaveFormDataCapture(Visualizer source, byte[] bytes, int rate) {}

        @Override public void onFftDataCapture(Visualizer source, byte[] bins, int rate) {
            if (source != meter || rate <= 0 || bins == null) return;
            int end = Math.min(bins.length / 2, (int) Math.ceil(210000.0 * bins.length / rate));
            double power = 0;
            for (int i = 2; i < 2 * end; i++) power += bins[i] * bins[i];
            send(Math.sqrt(power) / 128);
        }
    };
}
