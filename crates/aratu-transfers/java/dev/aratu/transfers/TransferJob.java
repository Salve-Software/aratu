package dev.aratu.transfers;

import android.app.job.JobInfo;
import android.app.job.JobParameters;
import android.app.job.JobScheduler;
import android.app.job.JobService;
import android.content.ComponentName;
import android.content.Context;
import android.os.Build;
import android.os.PersistableBundle;
import android.util.SparseArray;

import dev.aratu.AratuApplication;

/**
 * Keeps the process of the app while transfers are under way, and starts it for them once it has ended. There
 * is one job for all that need the same: a title to show or none, and any network or one that costs nothing.
 */
public final class TransferJob extends JobService {
    private static final int FIRST_ID = 0x41720000;
    private static final String TITLE = "title";
    private static final String CHANNEL_NAME = "channel";

    private final SparseArray<Watch> watches = new SparseArray<>();

    // The system takes each of these in turn, unless the app has used up what it may have of the one before.
    static void schedule(Context context, int terms, boolean isUnmetered, long toBring, long toSend,
            String title, String channelName) {
        PersistableBundle told = new PersistableBundle();
        told.putString(TITLE, title);
        told.putString(CHANNEL_NAME, channelName);
        JobInfo.Builder job = new JobInfo.Builder(
                FIRST_ID + terms, new ComponentName(context, TransferJob.class))
                .setRequiredNetworkType(isUnmetered
                        ? JobInfo.NETWORK_TYPE_UNMETERED : JobInfo.NETWORK_TYPE_ANY)
                .setEstimatedNetworkBytes(toBring, toSend)
                .setPersisted(true)
                .setExtras(told);
        JobScheduler jobs = context.getSystemService(JobScheduler.class);
        if (title != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            if (isTaken(jobs, job.setUserInitiated(true))) {
                return;
            }
            job.setUserInitiated(false);
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            if (isTaken(jobs, job.setExpedited(true))) {
                return;
            }
            job.setExpedited(false);
        }
        isTaken(jobs, job);
    }

    private static boolean isTaken(JobScheduler jobs, JobInfo.Builder job) {
        return jobs.schedule(job.build()) == JobScheduler.RESULT_SUCCESS;
    }

    static void cancel(Context context, int terms) {
        context.getSystemService(JobScheduler.class).cancel(FIRST_ID + terms);
    }

    @Override
    public boolean onStartJob(JobParameters job) {
        Watch watch = new Watch(job);
        watches.put(job.getJobId(), watch);
        watch.show(-1, job.getExtras().getString(TITLE));
        watch.start();
        return true;
    }

    @Override
    public boolean onStopJob(JobParameters job) {
        Watch watch = watches.get(job.getJobId());
        if (watch != null) {
            watch.isStopped = true;
        }
        boolean isOffline = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
                && job.getStopReason() == JobParameters.STOP_REASON_CONSTRAINT_CONNECTIVITY;
        AratuApplication.load(this);
        leave(job.getJobId() - FIRST_ID, isOffline);
        return true;
    }

    private final class Watch extends Thread {
        private final JobParameters job;
        private volatile boolean isStopped;

        Watch(JobParameters job) {
            super("aratu-transfer-job");
            this.job = job;
        }

        @Override
        public void run() {
            Context app = getApplicationContext();
            AratuApplication.load(app);
            String told = attend(app, job.getJobId() - FIRST_ID);
            while (told != null && !isStopped) {
                int end = told.indexOf(' ');
                show(Integer.parseInt(told.substring(0, end)), told.substring(end + 1));
                told = attend(app, job.getJobId() - FIRST_ID);
            }
            if (!isStopped) {
                jobFinished(job, false);
            }
        }

        // The system ends the app if a job that the user began shows nothing.
        private void show(int thousandths, String title) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE
                    && job.isUserInitiatedJob() && !isStopped) {
                int id = job.getJobId();
                String channelName = job.getExtras().getString(CHANNEL_NAME);
                setNotification(job, id, TransferNotice.of(TransferJob.this, id - FIRST_ID,
                        channelName, title, thousandths), JOB_END_NOTIFICATION_POLICY_REMOVE);
            }
        }
    }

    private static native String attend(Context app, int terms);

    private static native void leave(int terms, boolean isOffline);

    static native void stop(Context app, int terms);
}
