package dev.aratu.web;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import dev.aratu.AratuActivity;

import java.util.List;
import java.util.Locale;
import java.util.Set;

/** Shows a web page and reports its state to native code. The page ends above the keyboard. */
final class PageView extends FrameLayout {
    private static final Set<String> WEB_SCHEMES =
            Set.of("http", "https", "about", "blob", "data", "file", "javascript");

    private static final String REVEAL_FOCUSED_FIELD = "addEventListener('resize', () => {"
            + "document.activeElement?.scrollIntoView({ block: 'nearest', behavior: 'instant' });"
            + "}, { once: true })";

    private final long id;
    private WebView webView;
    private FullScreen fullScreen;
    private int keyboardInset;
    private boolean isKeyboardMoving;
    private boolean isScrollFollowed;

    PageView(Context context, long id) {
        super(context);
        this.id = id;
        setBackgroundColor(Color.WHITE);
        setWindowInsetsAnimationCallback(new KeyboardCallback());
        createWebView();
    }

    private static native void stateChanged(long id, String url, String title, int progress,
            boolean canGoBack, boolean canGoForward);

    private static native void pageEnded(long id);

    private static native void loadFailed(long id, String url, String message, int code);

    private static native void pageScrolled(long id, float across, float down);

    private static native void scriptFinished(long id, long scriptId, String result);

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
        webView.setWebViewClient(new PageClient());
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
        addView(webView);
        if (isScrollFollowed) {
            followScroll();
        }
    }

    private void chooseFiles(
            WebChromeClient.FileChooserParams parameters, ValueCallback<Uri[]> onChosen) {
        AratuActivity activity = (AratuActivity) getContext();
        activity.startForResult(parameters.createIntent(), files -> {
            int result = files == null ? Activity.RESULT_CANCELED : Activity.RESULT_OK;
            onChosen.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, files));
        });
    }

    private void reportState() {
        stateChanged(id, webView.getUrl(), webView.getTitle(), webView.getProgress(),
                webView.canGoBack(), webView.canGoForward());
    }

    void load(String url) {
        if (!"javascript".equalsIgnoreCase(Uri.parse(url).getScheme())) {
            webView.loadUrl(url);
        }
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
        pageScrolled(id, across / density, down / density);
    }

    void evaluate(String script, long scriptId) {
        webView.evaluateJavascript(script, result -> scriptFinished(id, scriptId, result));
    }

    // A web view can only be destroyed after it leaves the view hierarchy.
    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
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

    private final class PageClient extends WebViewClient {
        @Override
        public void onPageStarted(WebView view, String url, Bitmap icon) {
            reportState();
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            reportState();
        }

        @Override
        public void onReceivedError(
                WebView view, WebResourceRequest request, WebResourceError error) {
            if (request.isForMainFrame()) {
                loadFailed(id, request.getUrl().toString(), error.getDescription().toString(),
                        error.getErrorCode());
            }
        }

        @Override
        public void doUpdateVisitedHistory(WebView view, String url, boolean isReload) {
            reportState();
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            String scheme = request.getUrl().getScheme();
            boolean isWebPage =
                    scheme == null || WEB_SCHEMES.contains(scheme.toLowerCase(Locale.ROOT));
            if (!isWebPage && request.hasGesture()) {
                openInOtherApp(request.getUrl());
            }
            return !isWebPage;
        }

        private void openInOtherApp(Uri url) {
            Intent intent = new Intent(Intent.ACTION_VIEW, url);
            try {
                getContext().startActivity(intent.addCategory(Intent.CATEGORY_BROWSABLE));
            } catch (ActivityNotFoundException noAppForIt) {}
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            removeView(view);
            view.destroy();
            createWebView();
            pageEnded(id);
            return true;
        }
    }
}
