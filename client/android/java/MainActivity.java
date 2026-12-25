package space.wavedot.riir;

import android.app.Activity;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.view.*;
import android.webkit.*;
import android.widget.*;

public final class MainActivity extends Activity {
    static { System.loadLibrary("wavedot_android"); }
    private static native String startServer(String root);
    private String base;
    private static volatile String locale;

    static String label(Context context, int id) {
        String lang = locale;
        if (lang == null) return context.getString(id);
        android.content.res.Configuration config = new android.content.res.Configuration(context.getResources().getConfiguration());
        config.setLocale(java.util.Locale.forLanguageTag(lang));
        return context.createConfigurationContext(config).getString(id);
    }

    private WebView web;
    private ValueCallback<Uri[]> picker;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        new Thread(() -> {
            String url = startServer(getFilesDir().getAbsolutePath());
            runOnUiThread(() -> {
                if (!isDestroyed() && !isFinishing()) open(url);
            });
        }).start();
    }

    private void open(String url) {
        if (url == null) {
            TextView message = new TextView(this);
            message.setText(label(this, R.string.startup_failed));
            message.setGravity(Gravity.CENTER);
            setContentView(message);
            return;
        }
        base = url;
        FrameLayout root = new FrameLayout(this);
        root.setBackgroundColor(0xff141218);
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().setDecorFitsSystemWindows(false);
            root.setOnApplyWindowInsetsListener((v, insets) -> {
                android.graphics.Insets edges = insets.getInsets(WindowInsets.Type.systemBars()
                    | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(edges.left, edges.top, edges.right, edges.bottom);
                return WindowInsets.CONSUMED;
            });
        }
        web = new WebView(this);
        root.addView(web);
        setContentView(root);
        web.setBackgroundColor(0xff141218);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri target = request.getUrl();
                if (request.isForMainFrame() && request.hasGesture() && "https".equals(target.getScheme())) {
                    try { startActivity(new Intent(Intent.ACTION_VIEW, target).addCategory(Intent.CATEGORY_BROWSABLE)); }
                    catch (ActivityNotFoundException | SecurityException ignored) {
                        Toast.makeText(MainActivity.this, label(MainActivity.this, R.string.copy_link), Toast.LENGTH_SHORT).show();
                    }
                }
                return !target.toString().equals(url + "index.html");
            }
        });
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> result,
                                                       FileChooserParams params) {
                cancelPicker();
                picker = result;
                boolean music = params.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE;
                String[] accepted = params.getAcceptTypes();
                boolean images = accepted.length > 0 && accepted[0].startsWith("image/");
                Intent select = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                    .addCategory(Intent.CATEGORY_OPENABLE).setType(music ? "audio/*" : images ? "image/*" : "*/*")
                    .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, music);
                try { startActivityForResult(select, 1); }
                catch (ActivityNotFoundException ignored) { cancelPicker(); }
                return true;
            }
        });
        web.addJavascriptInterface(new PlayerControls(), "WavedotAndroid");
        PlaybackService.player = new java.lang.ref.WeakReference<>(web);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::goBack);
        }
        web.loadUrl(url + "index.html");
    }

    private void cancelPicker() {
        if (picker != null) picker.onReceiveValue(null);
        picker = null;
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != 1 || picker == null) return;
        if (resultCode != RESULT_OK || data == null) { cancelPicker(); return; }
        ClipData items = data.getClipData();
        Uri[] files = new Uri[items == null ? 1 : items.getItemCount()];
        for (int i = 0; i < files.length; i++) {
            files[i] = items == null ? data.getData() : items.getItemAt(i).getUri();
            if (files[i] == null || !"content".equals(files[i].getScheme())) { cancelPicker(); return; }
        }
        picker.onReceiveValue(files);
        picker = null;
    }

    public final class PlayerControls {
        private void send(Intent command, int generation) {
            command.setClass(MainActivity.this, PlaybackService.class);
            command.putExtra("generation", generation);
            runOnUiThread(() -> {
                if (isDestroyed()) return;
                try {
                    if (Build.VERSION.SDK_INT >= 26 && "begin".equals(command.getAction()))
                        startForegroundService(command);
                    else startService(command);
                } catch (IllegalStateException | SecurityException e) {
                    web.evaluateJavascript("window.androidPlayback?.(" + generation + ",'error',0,0)", null);
                }
            });
        }

        @JavascriptInterface public void language(String code) {
            if ("en".equals(code) || "ru".equals(code)) locale = code;
        }

        @JavascriptInterface public boolean canAnalyze() {
            return checkSelfPermission(android.Manifest.permission.RECORD_AUDIO)
                == android.content.pm.PackageManager.PERMISSION_GRANTED;
        }

        @JavascriptInterface public void requestAnalysis() {
            runOnUiThread(() -> requestPermissions(new String[]{android.Manifest.permission.RECORD_AUDIO}, 2));
        }

        @JavascriptInterface public void analyze(boolean enabled) {
            runOnUiThread(() -> PlaybackColors.enable(enabled));
        }

        @JavascriptInterface public void begin(int generation, String title, String artists) {
            send(new Intent("begin").putExtra("title", title).putExtra("artist", artists), generation);
        }

        @JavascriptInterface public void stream(int generation, String path, float volume) {
            if (path == null || !path.matches("media/[0-9a-f]{40}")) {
                send(new Intent("error"), generation);
                return;
            }
            send(new Intent("stream").putExtra("url", base + path)
                .putExtra("value", volume), generation);
        }

        @JavascriptInterface public void control(int generation, String action, float value) {
            if ("play".equals(action) || "pause".equals(action) || "clear".equals(action)
                    || "sleep".equals(action) || "seek".equals(action) || "volume".equals(action))
                send(new Intent(action).putExtra("value", value), generation);
        }
    }

    @Override public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        if (code == 2 && web != null && !isDestroyed()) {
            boolean granted = results.length > 0 && results[0] == android.content.pm.PackageManager.PERMISSION_GRANTED;
            web.evaluateJavascript("window.analysisPermission?.(" + granted + ")", null);
        }
    }

    @Override protected void onStart() {
        super.onStart();
        PlaybackColors.visible(true);
    }

    @Override protected void onStop() {
        PlaybackColors.visible(false);
        super.onStop();
    }

    private void goBack() {
        if (web == null) { finish(); return; }
        web.evaluateJavascript("window.playerBack?.()", handled -> {
            if (!"true".equals(handled)) moveTaskToBack(true);
        });
    }
    @Override public void onBackPressed() { goBack(); }
    @Override protected void onDestroy() {
        cancelPicker();
        PlaybackColors.enable(false);
        if (web != null) {
            ((ViewGroup) web.getParent()).removeView(web);
            web.destroy();
        }
        stopService(new Intent(this, PlaybackService.class));
        super.onDestroy();
    }
}
