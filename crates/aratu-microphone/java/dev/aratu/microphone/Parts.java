package dev.aratu.microphone;

import android.media.MediaCodec.BufferInfo;
import android.media.MediaExtractor;
import android.media.MediaFormat;
import android.media.MediaMuxer;

import java.io.File;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.List;

/** Makes one file of the parts of a recording. The sound in them stays as it is. */
final class Parts {
    private static final int LARGEST_FRAME = 16 * 1024;
    private static final long SAMPLES_IN_FRAME = 1_024;
    private static final long MICROS_IN_SECOND = 1_000_000;

    private final MediaMuxer joined;
    private final ByteBuffer frame = ByteBuffer.allocateDirect(LARGEST_FRAME);
    private int track = -1;
    private long end;

    private Parts(MediaMuxer joined) {
        this.joined = joined;
    }

    static boolean join(List<File> parts, File file) throws IOException {
        if (parts.size() == 1) {
            return parts.get(0).renameTo(file);
        }
        Parts all = new Parts(
                new MediaMuxer(file.getPath(), MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4));
        try {
            for (File part : parts) {
                all.add(part);
            }
            all.joined.stop();
            return true;
        } finally {
            all.joined.release();
        }
    }

    private void add(File part) throws IOException {
        MediaExtractor sound = new MediaExtractor();
        try {
            sound.setDataSource(part.getPath());
            sound.selectTrack(0);
            MediaFormat format = sound.getTrackFormat(0);
            if (track < 0) {
                track = joined.addTrack(format);
                joined.start();
            }
            int rate = format.getInteger(MediaFormat.KEY_SAMPLE_RATE);
            copy(sound, SAMPLES_IN_FRAME * MICROS_IN_SECOND / rate);
        } finally {
            sound.release();
        }
    }

    private void copy(MediaExtractor sound, long lengthOfFrame) {
        BufferInfo info = new BufferInfo();
        long begin = end;
        int size = sound.readSampleData(frame, 0);
        while (size >= 0) {
            long time = begin + Math.max(sound.getSampleTime(), 0);
            info.set(0, size, time, sound.getSampleFlags());
            joined.writeSampleData(track, frame, info);
            end = time + lengthOfFrame;
            sound.advance();
            size = sound.readSampleData(frame, 0);
        }
    }
}
