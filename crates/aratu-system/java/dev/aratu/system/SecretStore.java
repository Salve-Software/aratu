package dev.aratu.system;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import android.util.Log;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.KeyStore;
import java.security.ProviderException;
import java.security.ProviderException;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Keeps short texts encrypted, with a key that never leaves the key store of the system. */
final class SecretStore {
    private static final String NAME = "dev.aratu.secrets";
    private static final String KEY_STORE = "AndroidKeyStore";
    private static final String CIPHER = "AES/GCM/NoPadding";
    private static final int IV_BYTES = 12;
    private static final int TAG_BITS = 128;

    private SecretStore() {}

    // The text, and why it cannot be read. Both are null if there is none, as where a backup brought the
    // texts of another phone, which keeps the key.
    static synchronized String[] read(Context context, String name) {
        String stored = preferencesOf(context).getString(name, null);
        if (stored == null) {
            return new String[2];
        }
        try {
            SecretKey key = existingKey();
            if (key == null) {
                return new String[2];
            }
            byte[] bytes = Base64.decode(stored, Base64.NO_WRAP);
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.DECRYPT_MODE, key,
                    new GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES));
            cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
            byte[] text = cipher.doFinal(bytes, IV_BYTES, bytes.length - IV_BYTES);
            return new String[] {new String(text, StandardCharsets.UTF_8), null};
        } catch (GeneralSecurityException | IllegalArgumentException | ProviderException
                | java.io.IOException lost) {
            Log.w("Aratu", "the secret " + name + " cannot be read anymore", lost);
            return new String[] {null, withItsCause(lost)};
        }
    }

    // Why the text is not kept, or null. With a new key, the texts of the one from before are of no use.
    static synchronized String write(Context context, String name, String text) {
        SharedPreferences.Editor editor = preferencesOf(context).edit();
        if (text == null) {
            return reasonOf(editor.remove(name).commit());
        }
        try {
            SecretKey key = existingKey();
            if (key == null) {
                key = newKey();
                editor.clear();
            }
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.ENCRYPT_MODE, key);
            cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
            byte[] encrypted = cipher.doFinal(text.getBytes(StandardCharsets.UTF_8));
            byte[] iv = cipher.getIV();
            byte[] bytes = ByteBuffer.allocate(iv.length + encrypted.length)
                    .put(iv).put(encrypted).array();
            editor.putString(name, Base64.encodeToString(bytes, Base64.NO_WRAP));
            return reasonOf(editor.commit());
        } catch (GeneralSecurityException | ProviderException | java.io.IOException refused) {
            Log.w("Aratu", "cannot keep the secret " + name, refused);
            return withItsCause(refused);
        }
    }

    private static String reasonOf(boolean isWritten) {
        return isWritten ? null : "the disk does not take it";
    }

    private static String withItsCause(Exception problem) {
        Throwable cause = problem.getCause();
        return cause == null ? problem.toString() : problem + ", " + cause;
    }

    private static SecretKey existingKey() throws GeneralSecurityException, java.io.IOException {
        KeyStore store = KeyStore.getInstance(KEY_STORE);
        store.load(null);
        return (SecretKey) store.getKey(NAME, null);
    }

    private static SecretKey newKey() throws GeneralSecurityException {
        KeyGenerator generator =
                KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEY_STORE);
        int purposes = KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT;
        generator.init(new KeyGenParameterSpec.Builder(NAME, purposes)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build());
        return generator.generateKey();
    }

    private static SharedPreferences preferencesOf(Context context) {
        return context.getSharedPreferences(NAME, Context.MODE_PRIVATE);
    }
}
