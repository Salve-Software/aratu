package dev.aratu.pdf;

import android.annotation.TargetApi;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.pdf.LoadParams;
import android.graphics.pdf.PdfRenderer;
import android.graphics.pdf.RenderParams;
import android.graphics.pdf.content.PdfPageTextContent;
import android.os.Build;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.IOException;
import java.nio.ByteBuffer;

/** The pages of one document. It is of a thread of Rust. */
final class PageReader {
    static final int OPEN = 0;
    static final int DAMAGED = 1;
    static final int LOCKED = 2;

    private PdfRenderer document;
    private int problem = OPEN;

    PageReader(String path, String password) {
        try {
            open(ParcelFileDescriptor.open(new File(path), ParcelFileDescriptor.MODE_READ_ONLY),
                    password);
        } catch (SecurityException noPassword) {
            problem = LOCKED;
        } catch (IOException | RuntimeException noDocument) {
            problem = DAMAGED;
        }
    }

    private void open(ParcelFileDescriptor file, String password) throws IOException {
        document = password != null && knowsMore()
                ? new PdfRenderer(file, new LoadParams.Builder().setPassword(password).build())
                : new PdfRenderer(file);
    }

    private static boolean knowsMore() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM;
    }

    int problem() {
        return problem;
    }

    float[] sizes() {
        float[] sizes = new float[2 * document.getPageCount()];
        for (int number = 0; number < document.getPageCount(); number++) {
            try (PdfRenderer.Page page = document.openPage(number)) {
                sizes[2 * number] = page.getWidth();
                sizes[2 * number + 1] = page.getHeight();
            }
        }
        return sizes;
    }

    void draw(int number, float[] area, int width, int height, ByteBuffer texels) {
        Bitmap bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        bitmap.eraseColor(Color.WHITE);
        Matrix place = new Matrix();
        place.setTranslate(-area[0], -area[1]);
        place.postScale(width / area[2], height / area[3]);
        try (PdfRenderer.Page page = document.openPage(number)) {
            if (knowsMore()) {
                drawWithNotes(page, bitmap, place);
            } else {
                page.render(bitmap, null, place, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
            }
        }
        bitmap.copyPixelsToBuffer(texels);
        bitmap.recycle();
    }

    @TargetApi(Build.VERSION_CODES.VANILLA_ICE_CREAM)
    private static void drawWithNotes(PdfRenderer.Page page, Bitmap bitmap, Matrix place) {
        page.render(bitmap, null, place,
                new RenderParams.Builder(RenderParams.RENDER_MODE_FOR_DISPLAY)
                        .setRenderFlags(RenderParams.FLAG_RENDER_TEXT_ANNOTATIONS
                                | RenderParams.FLAG_RENDER_HIGHLIGHT_ANNOTATIONS)
                        .build());
    }

    String text(int number) {
        if (!knowsMore()) {
            return "";
        }
        StringBuilder words = new StringBuilder();
        try (PdfRenderer.Page page = document.openPage(number)) {
            for (PdfPageTextContent part : page.getTextContents()) {
                words.append(part.getText());
            }
        }
        return words.toString();
    }

    void close() {
        if (document != null) {
            document.close();
        }
    }
}
