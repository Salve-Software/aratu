package dev.aratu.refresh;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.app.job.JobWorkItem;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.os.Build;
import android.os.Bundle;
import dev.aratu.AratuApplication;
import java.util.ArrayList;
import java.util.List;

/** Wakes the app for work without a screen: every so often, or at once with what its server said. */
public final class RefreshJob extends JobService {
    private static final int EVERY_SO_OFTEN = 0x41720100;
    private static final int AT_ONCE = 0x41720101;
    private static final Object ONE_AT_A_TIME = new Object();

    // The first time is not at once, and one that waits keeps its time however often the app opens.
    static void every(Context context, long millis) {
        JobInfo job = job(context, EVERY_SO_OFTEN)
                .setPeriodic(millis, millis / 2)
                .setPersisted(true)
                .build();
        if (!job.equals(jobs(context).getPendingJob(EVERY_SO_OFTEN))) {
            jobs(context).schedule(job);
        }
    }

    static void never(Context context) {
        jobs(context).cancel(EVERY_SO_OFTEN);
    }

    static void begin(Context context, String[] words) {
        Bundle told = new Bundle();
        for (int index = 0; index < words.length; index += 2) {
            told.putString(words[index], words[index + 1]);
        }
        atOnce(context, told);
    }

    static void atOnce(Context context, Bundle told) {
        JobInfo.Builder job = job(context, AT_ONCE);
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            job.setExpedited(true);
        }
        Intent work = told == null ? new Intent() : new Intent().putExtras(told);
        jobs(context).enqueue(job.build(), new JobWorkItem(work));
    }

    private static JobInfo.Builder job(Context context, int id) {
        return new JobInfo.Builder(id, new ComponentName(context, RefreshJob.class))
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY);
    }

    private static JobScheduler jobs(Context context) {
        return context.getSystemService(JobScheduler.class);
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        new Thread(() -> work(job), "aratu-refresh").start();
        return true;
    }

    // What was begun ends with the process. The next time comes by itself, and a message comes again.
    @Override
    public boolean onStopJob(JobParameters job) {
        return job.getJobId() == AT_ONCE;
    }

    private void work(JobParameters job) {
        AratuApplication.load(this);
        if (job.getJobId() == EVERY_SO_OFTEN) {
            refreshWith(null);
            jobFinished(job, false);
            return;
        }
        for (JobWorkItem next = job.dequeueWork(); next != null; next = job.dequeueWork()) {
            refreshWith(next.getIntent().getExtras());
            job.completeWork(next);
        }
    }

    private void refreshWith(Bundle told) {
        List<String> words = new ArrayList<>();
        for (String name : told == null ? List.<String>of() : told.keySet()) {
            words.add(name);
            words.add(told.getString(name));
        }
        synchronized (ONE_AT_A_TIME) {
            refresh(getApplicationContext(), words.toArray(new String[0]));
        }
    }

    private static native void refresh(Context app, String[] data);
}
