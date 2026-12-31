package dev.aratu.web;

import android.annotation.SuppressLint;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.webkit.CookieManager;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import dev.aratu.AratuDelegate;

import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.Consumer;

/** Shows a web page and reports its state to native code. The page ends above the keyboard. */
final class PageView extends FrameLayout {
    private static final String REVEAL_FOCUSED_FIELD = "addEventListener('resize', () => {"
            + "document.activeElement?.scrollIntoView({ block: 'nearest', behavior: 'instant' });"
            + "}, { once: true })";

    private static final String TOO_OLD = "the web view of this phone is too old for this page";

    private final long id;
    private final PageClient client;
    private final PrivateStore store;
    private final List<Consumer<WebView>> listeners = new ArrayList<>();
    private MeasuredWebView webView;
    private FullScreen fullScreen;
    private Runnable load;
    private int keyboardInset;
    private boolean isKeyboardMoving;
    private boolean isScrollFollowed;
    private boolean isStoreReady;
    private boolean isTooOld;
    private boolean isLeaving;

    PageView(Context context, long id, boolean isPrivate, long page) {
        super(context);
        this.id = id;
        client = new PageClient(this, id);
        store = isPrivate ? PrivateStore.of(page, WebViewExtras::emptyStore) : null;
        setBackgroundColor(Color.WHITE);
        setWindowInsetsAnimationCallback(new KeyboardCallback());
        createWebView();
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void createWebView() {
        webView = new MeasuredWebView(getContext());
        isStoreReady = store == null;
        if (store != null && WebViewExtras.useStore(webView, store.name())) {
            store.enter(this::loadWhatWaited);
        } else {
            isTooOld |= store != null;
        }
        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowContentAccess(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        webView.setWebViewClient(client);
        webView.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onProgressChanged(WebView view, int progress) {
                reportState();
            }

            @Override
            public void onReceivedTitle(WebView view, String title) {
                reportState();
            }

            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> onChosen,
                    FileChooserParams parameters) {
                chooseFiles(parameters, onChosen);
                return true;
            }

            @Override
            public void onShowCustomView(View content, CustomViewCallback callback) {
                fullScreen = new FullScreen(
                        getContext(), content, callback::onCustomViewHidden);
                fullScreen.show();
            }

            @Override
            public void onHideCustomView() {
                fullScreen.dismiss();
            }
        });
        webView.setDownloadListener(
                (url, agent, disposition, type, length) -> openElsewhere(url));
        listeners.forEach(listener -> listener.accept(webView));
        addView(webView);
        if (isScrollFollowed) {
            followScroll();
        }
    }

    private void loadWhatWaited() {
        isStoreReady = true;
        if (load != null) {
            load.run();
            load = null;
        }
    }

    private void loadOnceStoreIsReady(String url, Runnable load) {
        if (isTooOld) {
            Native.loadFailed(id, url, TOO_OLD, WebViewClient.ERROR_UNKNOWN);
        } else if (isStoreReady) {
            load.run();
        } else {
            this.load = load;
        }
    }

    void execute(String command, String[] texts, long number) {
        switch (command) {
            case "load":
                load(texts);
                break;
            case "loadForm":
                loadForm(texts[0], texts[1]);
                break;
            case "loadHtml":
                loadHtml(texts[0], texts.length > 1 ? texts[1] : null);
                break;
            case "goBack":
                webView.goBack();
                break;
            case "goForward":
                webView.goForward();
                break;
            case "reload":
                webView.reload();
                break;
            case "stop":
                stop();
                break;
            case "followScroll":
                followScroll();
                break;
            case "listen":
                listen(texts[0], Arrays.copyOfRange(texts, 1, texts.length), (int) number);
                break;
            case "evaluate":
                evaluate(texts[0], number);
                break;
            default:
                throw new IllegalArgumentException(command);
        }
    }

    void replaceView() {
        removeView(webView);
        destroyView();
        createWebView();
    }

    private void destroyView() {
        webView.destroy();
        if (store != null && !isTooOld) {
            store.leave();
        }
    }

    private void listen(String name, String[] sites, int listener) {
        Consumer<WebView> listen = view -> isTooOld |= !WebViewExtras.listen(
                view, name, sites, text -> Native.said(id, listener, text));
        listeners.add(listen);
        listen.accept(webView);
    }

    void setLeaving(boolean isLeaving) {
        this.isLeaving = isLeaving;
    }

    private void chooseFiles(
            WebChromeClient.FileChooserParams parameters, ValueCallback<Uri[]> onChosen) {
        AratuDelegate.of(getContext()).startForResult(parameters.createIntent(),
                chosen -> onChosen.onReceiveValue(OtherApps.filesIn(chosen)));
    }

    void reportState() {
        if (!isLeaving) {
            Native.stateChanged(id, webView.getUrl(), webView.getTitle(), webView.getProgress(),
                    webView.canGoBack(), webView.canGoForward());
        }
    }

    private void load(String... urlAndHeaders) {
        String url = urlAndHeaders[0];
        if ("javascript".equalsIgnoreCase(Uri.parse(url).getScheme())) {
            return;
        }
        Map<String, String> named = new TreeMap<>(String.CASE_INSENSITIVE_ORDER);
        for (int at = 1; at < urlAndHeaders.length; at += 2) {
            named.put(urlAndHeaders[at], urlAndHeaders[at + 1]);
        }
        client.expect(url);
        loadOnceStoreIsReady(url, () -> webView.loadUrl(url, named));
    }

    private void loadForm(String url, String form) {
        client.expect(url);
        byte[] sent = form.getBytes(StandardCharsets.US_ASCII);
        loadOnceStoreIsReady(url, () -> webView.postUrl(url, sent));
    }

    void openElsewhere(String link) {
        OtherApps.open(getContext(), link, this::load);
    }

    private void loadHtml(String html, String address) {
        loadOnceStoreIsReady(address, () -> webView.loadDataWithBaseURL(
                address, html, "text/html", "utf-8", address));
    }

    private void stop() {
        load = null;
        webView.stopLoading();
    }

    private void followScroll() {
        isScrollFollowed = true;
        webView.follow(sides -> Native.pageScrolled(id, sides));
    }

    void holdSize() {
        webView.hold();
    }

    void tellSize() {
        webView.measure();
    }

    void tellFinished() {
        webView.finish(() -> Native.pageFinished(id));
    }

    private void evaluate(String script, long scriptId) {
        webView.evaluateJavascript(script, result -> Native.scriptFinished(id, scriptId, result));
    }

    // The web view writes a cookie half a minute after it came, and an app that is left may end before.
    @Override
    protected void onWindowVisibilityChanged(int visibility) {
        super.onWindowVisibilityChanged(visibility);
        if (visibility == GONE) {
            new Thread(CookieManager.getInstance()::flush, "aratu-cookies").start();
        }
    }

    // A web view can only be destroyed after it leaves the view hierarchy.
    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        if (fullScreen != null) {
            fullScreen.dismiss();
        }
        new Handler(Looper.getMainLooper()).post(this::destroyView);
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets insets) {
        int keyboard = WindowInsets.Type.ime();
        keyboardInset = insets.getInsets(keyboard).bottom;
        updatePadding();
        return new WindowInsets.Builder(insets).setInsets(keyboard, Insets.NONE).build();
    }

    // The page only shrinks once the keyboard is in place, and grows before it leaves, so what is
    // behind the page is never visible.
    private void updatePadding() {
        if (keyboardInset < getPaddingBottom()) {
            setPadding(0, 0, 0, keyboardInset);
        } else if (keyboardInset > getPaddingBottom() && !isKeyboardMoving) {
            webView.evaluateJavascript(
                    REVEAL_FOCUSED_FIELD, result -> setPadding(0, 0, 0, keyboardInset));
        }
    }

    private final class KeyboardCallback extends WindowInsetsAnimation.Callback {
        KeyboardCallback() {
            super(DISPATCH_MODE_STOP);
        }

        private void setMoving(WindowInsetsAnimation animation, boolean moving) {
            if ((animation.getTypeMask() & WindowInsets.Type.ime()) != 0) {
                isKeyboardMoving = moving;
                updatePadding();
            }
        }

        @Override
        public void onPrepare(WindowInsetsAnimation animation) {
            setMoving(animation, true);
        }

        @Override
        public WindowInsets onProgress(WindowInsets insets, List<WindowInsetsAnimation> running) {
            return insets;
        }

        @Override
        public void onEnd(WindowInsetsAnimation animation) {
            setMoving(animation, false);
        }
    }
}
