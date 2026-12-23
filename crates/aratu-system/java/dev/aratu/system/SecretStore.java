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
import java.security.SecureRandom;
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

    static synchronized String read(Context context, String name) {
        String stored = preferencesOf(context).getString(name, null);
        if (stored == null) {
            return null;
        }
        try {
            byte[] bytes = Base64.decode(stored, Base64.NO_WRAP);
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.DECRYPT_MODE, key(),
                    new GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES));
            cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
            byte[] text = cipher.doFinal(bytes, IV_BYTES, bytes.length - IV_BYTES);
            return new String(text, StandardCharsets.UTF_8);
        } catch (GeneralSecurityException | IllegalArgumentException | java.io.IOException lost) {
            Log.w("Aratu", "the secret " + name + " cannot be read anymore", lost);
            return null;
        }
    }

    static synchronized void write(Context context, String name, String text) {
        SharedPreferences.Editor editor = preferencesOf(context).edit();
        if (text == null) {
            editor.remove(name).commit();
            return;
        }
        try {
            Cipher cipher = Cipher.getInstance(CIPHER);
            cipher.init(Cipher.ENCRYPT_MODE, key());
            cipher.updateAAD(name.getBytes(StandardCharsets.UTF_8));
            byte[] encrypted = cipher.doFinal(text.getBytes(StandardCharsets.UTF_8));
            byte[] iv = cipher.getIV();
            byte[] bytes = ByteBuffer.allocate(iv.length + encrypted.length)
                    .put(iv).put(encrypted).array();
            editor.putString(name, Base64.encodeToString(bytes, Base64.NO_WRAP)).commit();
        } catch (GeneralSecurityException | java.io.IOException refused) {
            Log.w("Aratu", "cannot keep the secret " + name, refused);
        }
    }

    private static SecretKey key() throws GeneralSecurityException, java.io.IOException {
        KeyStore store = KeyStore.getInstance(KEY_STORE);
        store.load(null);
        SecretKey existing = (SecretKey) store.getKey(NAME, null);
        if (existing != null) {
            return existing;
        }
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
