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
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.widget.FrameLayout;

import dev.aratu.AratuDelegate;

import java.util.List;

/** Shows a web page and reports its state to native code. The page ends above the keyboard. */
final class PageView extends FrameLayout {
    private static final String REVEAL_FOCUSED_FIELD = "addEventListener('resize', () => {"
            + "document.activeElement?.scrollIntoView({ block: 'nearest', behavior: 'instant' });"
            + "}, { once: true })";

    private final long id;
    private final PageClient client;
    private WebView webView;
    private FullScreen fullScreen;
    private int keyboardInset;
    private boolean isKeyboardMoving;
    private boolean isScrollFollowed;

    PageView(Context context, long id) {
        super(context);
        this.id = id;
        client = new PageClient(this, id);
        setBackgroundColor(Color.WHITE);
        setWindowInsetsAnimationCallback(new KeyboardCallback());
        createWebView();
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void createWebView() {
        webView = new WebView(getContext());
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
        addView(webView);
        if (isScrollFollowed) {
            followScroll();
        }
    }

    void replaceView() {
        removeView(webView);
        webView.destroy();
        createWebView();
    }

    private void chooseFiles(
            WebChromeClient.FileChooserParams parameters, ValueCallback<Uri[]> onChosen) {
        AratuDelegate.of(getContext()).startForResult(parameters.createIntent(),
                chosen -> onChosen.onReceiveValue(OtherApps.filesIn(chosen)));
    }

    void reportState() {
        Native.stateChanged(id, webView.getUrl(), webView.getTitle(), webView.getProgress(),
                webView.canGoBack(), webView.canGoForward());
    }

    void load(String url) {
        if (!"javascript".equalsIgnoreCase(Uri.parse(url).getScheme())) {
            client.expect(url);
            webView.loadUrl(url);
        }
    }

    void openElsewhere(String link) {
        OtherApps.open(getContext(), link, this::load);
    }

    void loadHtml(String html) {
        webView.loadDataWithBaseURL(null, html, "text/html", "utf-8", null);
    }

    void goBack() {
        webView.goBack();
    }

    void goForward() {
        webView.goForward();
    }

    void reload() {
        webView.reload();
    }

    void stop() {
        webView.stopLoading();
    }

    void followScroll() {
        isScrollFollowed = true;
        webView.setOnScrollChangeListener(
                (view, across, down, fromAcross, fromDown) -> reportScroll(across, down));
        reportScroll(webView.getScrollX(), webView.getScrollY());
    }

    private void reportScroll(int across, int down) {
        float density = getResources().getDisplayMetrics().density;
        Native.pageScrolled(id, across / density, down / density);
    }

    void evaluate(String script, long scriptId) {
        webView.evaluateJavascript(script, result -> Native.scriptFinished(id, scriptId, result));
    }

    // A web view can only be destroyed after it leaves the view hierarchy.
    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        if (fullScreen != null) {
            fullScreen.dismiss();
        }
        new Handler(Looper.getMainLooper()).post(webView::destroy);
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
