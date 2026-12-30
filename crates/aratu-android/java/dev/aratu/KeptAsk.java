package dev.aratu;

/**
 * Names what an activity is started for, if the system may end the process before it answers. The next
 * process asks again by the same name, and gets that answer. See {@link AratuDelegate#startForResult}.
 */
public final class KeptAsk {
    public final String name;
    public final boolean isAgain;

    public KeptAsk(String name, boolean isAgain) {
        this.name = name;
        this.isAgain = isAgain;
    }
}
