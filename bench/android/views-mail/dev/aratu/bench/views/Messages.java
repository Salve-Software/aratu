package dev.aratu.bench.views;

/** The sample messages of the {@code mail} example, generated from their index. */
final class Messages {
    static final int COUNT = 1_000;

    private static final String[] NAMES = {
        "Ana Ribeiro", "Bruno Costa", "Carla Mendes", "Diego Alves", "Elisa Nunes", "Felipe Souza",
        "Gabriela Lima", "Heitor Rocha", "Isabela Martins", "João Pereira", "Larissa Gomes",
        "Mateus Carvalho",
    };
    private static final String[] SUBJECTS = {
        "Tide table for the weekend", "Photos from the mangrove 🦀", "Your order is on its way",
        "Notes from Tuesday", "Can we move the review?", "Boat maintenance, second estimate",
        "Dinner on Saturday", "Invoice 2047",
    };
    private static final String[] PARAGRAPHS = {
        "Low tide is at 6:12 on Saturday, which leaves us about three hours to walk to the far bank and back before the channel fills.",
        "I put the photos in the shared folder. The one with the crab halfway up the root is the best of the set, and nobody has noticed the second one behind it yet.",
        "We agreed on two things: the parts are ordered this week, and the engine stays out of the water until someone who is not me has looked at it.",
        "Thursday is full on my side. Friday before noon works, or any time on Monday if the others can make it.",
        "Bring water, a hat and shoes you do not mind losing. The mud on the last stretch takes one every year.",
        "Let me know if anything here looks wrong, and I will fix it before it goes out.",
    };
    private static final String[] TIMES = {"9:41", "8:15", "Yesterday", "Sunday", "Friday", "Dec 12"};
    private static final int[] FACES = {
        0xffdc2626, 0xffd97706, 0xff059669, 0xff0891b2, 0xff7c3aed, 0xffdb2777,
    };

    private Messages() {}

    static String sender(int index) {
        return NAMES[index * 5 % NAMES.length];
    }

    static String initials(int index) {
        String sender = sender(index);
        return sender.substring(0, 1) + sender.charAt(sender.indexOf(' ') + 1);
    }

    static String subject(int index) {
        return SUBJECTS[index * 3 % SUBJECTS.length];
    }

    static String preview(int index) {
        return PARAGRAPHS[index % PARAGRAPHS.length];
    }

    static String time(int index) {
        return TIMES[Math.min(index / 4, TIMES.length - 1)];
    }

    static int face(int index) {
        return FACES[index % FACES.length];
    }
}
