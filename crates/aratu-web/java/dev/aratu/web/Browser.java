package dev.aratu.web;

import android.annotation.SuppressLint;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import java.util.List;
import java.util.Locale;
import java.util.Set;

/** A page of the web, which tells native code what becomes of it under the number it was given. */
final class Browser extends FrameLayout {
    /** What an address begins with if a page can be there; any other is for another app. */
    private static final Set<String> OF_PAGES =
            Set.of("http", "https", "about", "blob", "data", "file", "javascript");

    /** Has the page show the field that is written in, once it is smaller by the keyboard. */
    private static final String SHOW_FIELD = "addEventListener('resize', () => {"
            + "document.activeElement?.scrollIntoView({ block: 'nearest', behavior: 'instant' });"
            + "}, { once: true })";

    private final long number;
    private WebView page;
    /** Where the page was as the process that had it ended, for it to be loaded again. */
    private String lost;
    /** How much of the end of the page the keyboard covers, or will once it is there. */
    private int covered;
    private boolean keyboardMoves;

    Browser(Context context, long number) {
        super(context);
        this.number = number;
        setBackgroundColor(Color.WHITE);
        setWindowInsetsAnimationCallback(new Keyboard());
        open();
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void open() {
        page = new WebView(getContext());
        WebSettings settings = page.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowContentAccess(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        page.setWebViewClient(new Way());
        page.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onProgressChanged(WebView page, int progress) {
                tell();
            }

            @Override
            public void onReceivedTitle(WebView page, String title) {
                tell();
            }
        });
        addView(page);
    }

    /**
     * The page ends above the keyboard, for the field that is written in to show, from when that is
     * all there to when it begins to leave: what is behind the page is never seen.
     */
    private void makeRoom() {
        if (covered < getPaddingBottom()) {
            setPadding(0, 0, 0, covered);
        } else if (covered > getPaddingBottom() && !keyboardMoves) {
            page.evaluateJavascript(SHOW_FIELD, done -> setPadding(0, 0, 0, covered));
        }
    }

    @Override
    public WindowInsets onApplyWindowInsets(WindowInsets edges) {
        int keyboard = WindowInsets.Type.ime();
        covered = edges.getInsets(keyboard).bottom;
        makeRoom();
        return new WindowInsets.Builder(edges).setInsets(keyboard, Insets.NONE).build();
    }

    private final class Keyboard extends WindowInsetsAnimation.Callback {
        Keyboard() {
            super(DISPATCH_MODE_STOP);
        }

        private void hear(WindowInsetsAnimation goes, boolean moves) {
            if ((goes.getTypeMask() & WindowInsets.Type.ime()) != 0) {
                keyboardMoves = moves;
                makeRoom();
            }
        }

        @Override
        public void onPrepare(WindowInsetsAnimation goes) {
            hear(goes, true);
        }

        @Override
        public WindowInsets onProgress(WindowInsets edges, List<WindowInsetsAnimation> running) {
            return edges;
        }

        @Override
        public void onEnd(WindowInsetsAnimation goes) {
            hear(goes, false);
        }
    }

    private void tell() {
        String address = lost == null ? page.getUrl() : lost;
        told(number, address, page.getTitle(), page.getProgress(), page.canGoBack(),
                page.canGoForward());
    }

    void load(String address) {
        lost = null;
        if (!"javascript".equalsIgnoreCase(Uri.parse(address).getScheme())) {
            page.loadUrl(address);
        }
    }

    void show(String html) {
        lost = null;
        page.loadDataWithBaseURL(null, html, "text/html", "utf-8", null);
    }

    void back() {
        page.goBack();
    }

    void forward() {
        page.goForward();
    }

    void reload() {
        if (lost == null) {
            page.reload();
        } else {
            load(lost);
        }
    }

    void stop() {
        page.stopLoading();
    }

    void run(String script, long question) {
        page.evaluateJavascript(script, answer -> answered(number, question, answer));
    }

    /** Only once it is out of the hierarchy it was in may a page be let go of. */
    @Override
    protected void onDetachedFromWindow() {
        super.onDetachedFromWindow();
        new Handler(Looper.getMainLooper()).post(page::destroy);
    }

    private final class Way extends WebViewClient {
        @Override
        public void onPageStarted(WebView page, String address, Bitmap icon) {
            tell();
        }

        @Override
        public void onPageFinished(WebView page, String address) {
            tell();
        }

        @Override
        public void doUpdateVisitedHistory(WebView page, String address, boolean again) {
            tell();
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView page, WebResourceRequest request) {
            String scheme = request.getUrl().getScheme();
            boolean ours = scheme == null || OF_PAGES.contains(scheme.toLowerCase(Locale.ROOT));
            if (!ours && request.hasGesture()) {
                Intent other = new Intent(Intent.ACTION_VIEW, request.getUrl());
                try {
                    getContext().startActivity(other.addCategory(Intent.CATEGORY_BROWSABLE));
                } catch (ActivityNotFoundException nobody) {
                    return true;
                }
            }
            return !ours;
        }

        /** Without an answer the process of the app ends with that of the page. */
        @Override
        public boolean onRenderProcessGone(WebView gone, RenderProcessGoneDetail detail) {
            lost = gone.getUrl();
            removeView(gone);
            gone.destroy();
            open();
            tell();
            return true;
        }
    }

    private static native void told(long number, String address, String title, int progress,
            boolean goesBack, boolean goesForward);

    private static native void answered(long number, long question, String answer);
}
