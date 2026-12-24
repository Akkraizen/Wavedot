package space.wavedot.riir;

import android.app.*;
import android.content.*;
import android.media.*;
import android.media.session.*;
import android.net.Uri;
import android.os.*;
import android.webkit.WebView;
import android.view.View;
import java.io.IOException;
import java.lang.ref.WeakReference;

public final class PlaybackService extends Service {
    private static final String CHANNEL = "playback";
    static WeakReference<WebView> player = new WeakReference<>(null);
    private final Handler handler = new Handler(Looper.getMainLooper());
    private final AudioAttributes music = new AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build();
    private MediaSession session;
    private MediaPlayer media;
    private AudioManager manager;
    private PowerManager.WakeLock transition;
    private int generation, position, duration;
    private String title, artist;
    private float volume;
    private boolean ready, playing, requested, focused, interrupted;

    private final BroadcastReceiver unplugged = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) { pause(false); }
    };

    private final AudioManager.OnAudioFocusChangeListener focus = change -> {
        if (change == AudioManager.AUDIOFOCUS_GAIN) {
            if (interrupted) play();
        } else if (change == AudioManager.AUDIOFOCUS_LOSS) {
            pause(false);
        } else if (playing) {
            pause(true);
        }
    };

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public void onCreate() {
        super.onCreate();
        manager = getSystemService(AudioManager.class);
        transition = getSystemService(PowerManager.class).newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK, "Wavedot:trackChange");
        transition.setReferenceCounted(false);
        IntentFilter filter = new IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(unplugged, filter, RECEIVER_NOT_EXPORTED);
        else registerReceiver(unplugged, filter);
        if (Build.VERSION.SDK_INT >= 26) {
            getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CHANNEL, MainActivity.label(this, R.string.music), NotificationManager.IMPORTANCE_LOW));
        }
        session = new MediaSession(this, "Wavedot");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { play(); }
            @Override public void onPause() { pause(false); }
            @Override public void onSkipToPrevious() { command("prev()"); }
            @Override public void onSkipToNext() { command("next()"); }
            @Override public void onSeekTo(long ms) { seek((int) ms); }
            @Override public void onStop() { pause(false); }
        });
        session.setActive(true);
    }

    private void command(String script) {
        WebView web = player.get();
        if (web != null) web.evaluateJavascript(script, null);
    }

    private void emit(String event) {
        command("window.androidPlayback?.(" + generation + ",'" + event + "'," + position + "," + duration + ")");
    }

    private final Runnable progress = new Runnable() {
        @Override public void run() {
            if (!playing) return;
            position = media.getCurrentPosition();
            emit("timeupdate");
            WebView web = player.get();
            handler.postDelayed(this, web != null && web.getWindowVisibility() == View.VISIBLE ? 250 : 1000);
        }
    };

    private final Runnable sleep = () -> {
        pause(false);
        emit("sleep");
    };

    private final Runnable timeout = () -> {
        if (requested) failed();
        else idle();
    };

    private void buffering() {
        handler.removeCallbacks(timeout);
        transition.acquire(60000);
        handler.postDelayed(timeout, 55000);
        notifyState(PlaybackState.STATE_BUFFERING);
    }

    private void releaseTransition() {
        handler.removeCallbacks(timeout);
        if (transition.isHeld()) transition.release();
    }

    private void releaseMedia() {
        PlaybackColors.track(0, 0);
        handler.removeCallbacks(progress);
        ready = playing = interrupted = false;
        if (media != null) media.release();
        media = null;
    }

    private void idle() {
        releaseTransition();
        if (focused && !interrupted) {
            manager.abandonAudioFocus(focus);
            focused = false;
        }
        notifyState(PlaybackState.STATE_PAUSED);
        stopForeground(STOP_FOREGROUND_DETACH);
    }

    private void failed() {
        releaseMedia();
        requested = false;
        emit("error");
        idle();
    }

    private void prepare(String url, float level) throws IOException {
        media = new MediaPlayer();
        media.setAudioAttributes(music);
        media.setWakeMode(this, PowerManager.PARTIAL_WAKE_LOCK);
        volume = level;
        media.setOnPreparedListener(p -> {
            if (p != media) return;
            ready = true;
            duration = Math.max(0, p.getDuration());
            emit("loadedmetadata");
            if (requested) play();
        });
        media.setOnCompletionListener(p -> {
            if (p != media) return;
            handler.removeCallbacks(progress);
            PlaybackColors.track(0, 0);
            playing = requested = false;
            position = duration;
            buffering();
            emit("ended");
        });
        media.setOnSeekCompleteListener(p -> {
            if (p != media) return;
            position = p.getCurrentPosition();
            emit("seeked");
            publishState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED);
        });
        media.setOnErrorListener((p, what, extra) -> {
            if (p == media) failed();
            return true;
        });
        media.setDataSource(this, Uri.parse(url));
        media.prepareAsync();
    }

    private void play() {
        if (playing || generation == 0) return;
        interrupted = false;
        requested = true;
        if (!ready) { buffering(); return; }
        try {
            notifyState(PlaybackState.STATE_BUFFERING);
            if (!focused) focused = manager.requestAudioFocus(focus, AudioManager.STREAM_MUSIC,
                AudioManager.AUDIOFOCUS_GAIN) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED;
            if (!focused) { pause(false); return; }
            media.setVolume(volume, volume);
            media.start();
            playing = true;
            releaseTransition();
            notifyState(PlaybackState.STATE_PLAYING);
            emit("playing");
            PlaybackColors.track(generation, media.getAudioSessionId());
            progress.run();
        } catch (IllegalStateException | SecurityException e) {
            failed();
        }
    }

    private void pause(boolean transientLoss) {
        interrupted = transientLoss;
        requested = false;
        if (playing) {
            media.setVolume(0, 0);
            media.pause();
            PlaybackColors.track(0, 0);
            position = media.getCurrentPosition();
            playing = false;
            handler.removeCallbacks(progress);
        }
        idle();
        emit("pause");
    }

    private void seek(int ms) {
        if (!ready) return;
        media.seekTo(Math.max(0, Math.min(ms, duration)));
    }

    @Override public int onStartCommand(Intent intent, int flags, int id) {
        if (intent == null || intent.getAction() == null) return START_NOT_STICKY;
        String action = intent.getAction();
        int gen = intent.getIntExtra("generation", generation);
        if ("begin".equals(action)) {
            releaseMedia();
            generation = gen;
            title = intent.getStringExtra("title");
            artist = intent.getStringExtra("artist");
            position = duration = 0;
            requested = true;
            buffering();
        } else if (gen == generation && generation != 0) {
            float value = intent.getFloatExtra("value", 0);
            switch (action) {
                case "stream":
                    try { prepare(intent.getStringExtra("url"), value); }
                    catch (IOException | RuntimeException e) { failed(); }
                    break;
                case "error": failed(); break;
                case "play": play(); break;
                case "pause": pause(false); break;
                case "seek": seek((int) value); break;
                case "sleep":
                    handler.removeCallbacks(sleep);
                    if (value > 0) handler.postDelayed(sleep, (long) value);
                    break;
                case "volume":
                    volume = value;
                    if (ready) media.setVolume(volume, volume);
                    break;
                case "prev": command("prev()"); break;
                case "toggle": if (requested) pause(false); else play(); break;
                case "next": command("next()"); break;
                case "clear": stopSelf(); break;
            }
        } else if (generation == 0) stopSelf();
        return START_NOT_STICKY;
    }

    private Notification.Action button(String key, int icon, String label) {
        PendingIntent action = PendingIntent.getService(this, 0,
            new Intent(this, PlaybackService.class).setAction(key), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Action.Builder(icon, label, action).build();
    }

    private void publishState(int state) {
        session.setPlaybackState(new PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS
                | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SEEK_TO)
            .setState(state, position, playing ? 1f : 0f).build());
    }

    private void notifyState(int state) {
        session.setMetadata(new MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, duration).build());
        publishState(state);
        Notification.Builder b = Build.VERSION.SDK_INT >= 26
            ? new Notification.Builder(this, CHANNEL) : new Notification.Builder(this);
        Notification notification = b.setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(title).setContentText(artist).setOnlyAlertOnce(true)
            .setContentIntent(PendingIntent.getActivity(this, 0,
                new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE))
            .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken())
                .setShowActionsInCompactView(0, 1, 2))
            .addAction(button("prev", android.R.drawable.ic_media_previous, MainActivity.label(this, R.string.previous)))
            .addAction(button("toggle", requested ? android.R.drawable.ic_media_pause
                : android.R.drawable.ic_media_play, MainActivity.label(this, requested ? R.string.pause : R.string.play)))
            .addAction(button("next", android.R.drawable.ic_media_next, MainActivity.label(this, R.string.next))).build();
        if (state == PlaybackState.STATE_PAUSED)
            getSystemService(NotificationManager.class).notify(1, notification);
        else startForeground(1, notification);
    }

    @Override public void onDestroy() {
        handler.removeCallbacks(sleep);
        releaseMedia();
        releaseTransition();
        if (focused) manager.abandonAudioFocus(focus);
        unregisterReceiver(unplugged);
        session.release();
        getSystemService(NotificationManager.class).cancel(1);
        super.onDestroy();
    }
}
