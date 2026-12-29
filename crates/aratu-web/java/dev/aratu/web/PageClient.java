package dev.aratu.web;

import android.graphics.Bitmap;
import android.net.Uri;
import android.net.http.SslError;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebView;
import android.webkit.WebViewClient;

import java.io.ByteArrayInputStream;
import java.util.Collections;
import java.util.Locale;
import java.util.Objects;
import java.util.Set;

/** Hears where a page goes and how that ends, and keeps it from where the rules of the app do not let it. */
final class PageClient extends WebViewClient {
    private static final Set<String> WEB_SCHEMES =
            Set.of("http", "https", "about", "blob", "data", "file", "javascript");
    private static final String NOWHERE = "about:blank";
    private static final int NO_CONTENT = 204;

    private final PageView page;
    private final long id;
    private String server;
    private String refusedUrl;
    private int httpError;
    private boolean isArriving;

    PageClient(PageView page, long id) {
        this.page = page;
        this.id = id;
    }

    void expect(String url) {
        server = Uri.parse(url).getHost();
    }

    @Override
    public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
        String url = request.getUrl().toString();
        if (request.isForMainFrame() && Native.isCaught(id, url)) {
            return true;
        }
        String scheme = request.getUrl().getScheme();
        boolean isWebPage = scheme == null || WEB_SCHEMES.contains(scheme.toLowerCase(Locale.ROOT));
        if (isWebPage && request.isForMainFrame()) {
            server = request.getUrl().getHost();
        } else if (!isWebPage && request.hasGesture()) {
            page.openElsewhere(url);
        }
        return !isWebPage;
    }

    // The method above is not asked about a form. The page stays where it is if there is no content.
    @Override
    public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
        boolean isForm = request.isForMainFrame() && !request.getMethod().equals("GET");
        if (!isForm || !Native.isCaught(id, request.getUrl().toString())) {
            return null;
        }
        return new WebResourceResponse("text/plain", "utf-8", NO_CONTENT, "No Content",
                Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
    }

    // Nobody is asked about a form that a server sends on to another one, so the page leaves again.
    @Override
    public void onPageStarted(WebView view, String url, Bitmap icon) {
        boolean isLeft = Native.isCaught(id, url);
        page.setLeaving(isLeft);
        if (isLeft) {
            leave(view);
            return;
        }
        isArriving = true;
        page.holdSize();
        Native.pageArrived(id, url.equals(refusedUrl) ? httpError : 0);
        refusedUrl = null;
        page.reportState();
    }

    private static void leave(WebView view) {
        view.stopLoading();
        if (view.canGoBack()) {
            view.goBack();
        } else {
            view.loadUrl(NOWHERE);
        }
    }

    @Override
    public void onPageFinished(WebView view, String url) {
        boolean isStopped = view.getProgress() < 100;
        if (isArriving && !isStopped) {
            isArriving = false;
            Native.pageFinished(id);
        }
        page.reportState();
    }

    @Override
    public void onPageCommitVisible(WebView view, String url) {
        page.tellSize();
    }

    @Override
    public void onReceivedHttpError(
            WebView view, WebResourceRequest request, WebResourceResponse answer) {
        if (request.isForMainFrame()) {
            refusedUrl = request.getUrl().toString();
            httpError = answer.getStatusCode();
        }
    }

    @Override
    public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
        if (request.isForMainFrame()) {
            isArriving = false;
            Native.loadFailed(id, request.getUrl().toString(), error.getDescription().toString(),
                    error.getErrorCode());
        }
    }

    @Override
    public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
        handler.cancel();
        if (Objects.equals(server, Uri.parse(error.getUrl()).getHost())) {
            Native.loadFailed(id, error.getUrl(), "its certificate is not trusted",
                    ERROR_FAILED_SSL_HANDSHAKE);
        }
    }

    @Override
    public void doUpdateVisitedHistory(WebView view, String url, boolean isReload) {
        page.reportState();
    }

    @Override
    public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
        page.replaceView();
        Native.pageEnded(id);
        return true;
    }
}
