package dev.aratu.web;

import android.webkit.WebStorage;
import android.webkit.WebView;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.Arrays;
import java.util.concurrent.Executor;
import java.util.function.Consumer;

/**
 * What the web view of the system offers beyond the classes of Android. It is asked as Google's library for it does,
 * by interfaces that a web view keeps for all apps that were built before it.
 */
final class WebViewExtras {
    private static final String GLUE = "org.chromium.support_lib_glue.SupportLibReflectionUtil";
    private static final String INTERFACE = "org.chromium.support_lib_boundary.%sBoundaryInterface";
    private static final String STORES = "MULTI_PROFILE";
    private static final String EMPTYING = "WEB_STORAGE_DELETE_BROWSING_DATA";
    private static final String WORDS = "WEB_MESSAGE_LISTENER";

    private WebViewExtras() {}

    // Gives a new view a store of its own. False is for a web view from before 2025, which cannot empty one.
    static boolean useStore(WebView view, String store) {
        if (!offers(STORES, EMPTYING)) {
            return false;
        }
        ask(providerOf(view), "WebViewProvider", "setProfile", store);
        return true;
    }

    static void emptyStore(String store, Runnable onEmpty) {
        if (!offers(STORES, EMPTYING)) {
            onEmpty.run();
            return;
        }
        Object stores = ask(factory(), "WebViewProviderFactory", "getProfileStore");
        Object own = ask(stores, "ProfileStore", "getOrCreateProfile", store);
        WebStorage storage = (WebStorage) ask(own, "Profile", "getWebStorage");
        Object converter = ask(factory(), "WebViewProviderFactory", "getWebkitToCompatConverter");
        Object emptied = ask(converter, "WebkitToCompatConverter", "convertWebStorage", storage);
        Executor atOnce = Runnable::run;
        ask(emptied, "WebStorage", "deleteBrowsingData", atOnce, onEmpty);
    }

    // Has the pages of some sites say texts by an object with this name. The web view sees to it that no other has it.
    static boolean listen(WebView view, String name, String[] sites, Consumer<String> onText) {
        if (!offers(WORDS)) {
            return false;
        }
        InvocationHandler listener = (proxy, method, arguments) -> {
            if (method.getDeclaringClass() == Object.class) {
                return method.invoke(onText, arguments);
            }
            if (method.getName().equals("getSupportedFeatures")) {
                return new String[] {WORDS};
            }
            boolean isWholePage = (Boolean) arguments[3];
            Object text = isWholePage ? ask(arguments[1], "WebMessage", "getData") : null;
            if (text != null) {
                onText.accept((String) text);
            }
            return null;
        };
        ask(providerOf(view), "WebViewProvider", "addWebMessageListener", name, sites, listener);
        return true;
    }

    private static boolean offers(String... features) {
        try {
            Object offered = ask(factory(), "WebViewProviderFactory", "getSupportedFeatures");
            return Arrays.asList((String[]) offered).containsAll(Arrays.asList(features));
        } catch (IllegalStateException unknown) {
            return false;
        }
    }

    private static Object providerOf(WebView view) {
        return ask(factory(), "WebViewProviderFactory", "createWebView", view);
    }

    private static Object factory() {
        try {
            Class<?> glue = Class.forName(GLUE, false, WebView.getWebViewClassLoader());
            return glue.getMethod("createWebViewProviderFactory").invoke(null);
        } catch (ReflectiveOperationException unknown) {
            throw new IllegalStateException(GLUE, unknown);
        }
    }

    private static Object ask(Object target, String type, String name, Object... arguments) {
        try {
            Class<?> asked = Class.forName(
                    String.format(INTERFACE, type), false, WebView.getWebViewClassLoader());
            for (Method method : asked.getMethods()) {
                if (method.getName().equals(name) && method.getParameterCount() == arguments.length) {
                    return ((InvocationHandler) target).invoke(null, method, arguments);
                }
            }
        } catch (Throwable failure) {
            throw new IllegalStateException(name, failure);
        }
        throw new IllegalStateException(name);
    }
}
