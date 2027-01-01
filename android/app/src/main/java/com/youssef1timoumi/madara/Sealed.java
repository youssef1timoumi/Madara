package com.youssef1timoumi.madara;

import org.json.JSONException;
import org.json.JSONObject;

import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.NoSuchAlgorithmException;
import java.security.SecureRandom;

import javax.crypto.Cipher;
import javax.crypto.spec.IvParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/** Everything goes over the network sealed with the code's key. src/link.rs has the other side. */
final class Sealed {
    static final byte[] ASKS = "madara 1 asks".getBytes(StandardCharsets.UTF_8);
    static final byte[] SAYS = "madara 1 says".getBytes(StandardCharsets.UTF_8);
    static final int NONCE = 12;
    private static final SecureRandom RANDOM = new SecureRandom();

    final JSONObject head;
    final byte[] body;

    private Sealed(JSONObject head, byte[] body) {
        this.head = head;
        this.body = body;
    }

    private static Cipher cipher(int mode, byte[] key, byte[] nonce, byte[] about) throws GeneralSecurityException {
        Cipher c;
        try {
            c = Cipher.getInstance("ChaCha20/Poly1305/NoPadding");
        } catch (NoSuchAlgorithmException e) {
            // Java's name for it, where the tests run.
            c = Cipher.getInstance("ChaCha20-Poly1305");
        }
        c.init(mode, new SecretKeySpec(key, "ChaCha20"), new IvParameterSpec(nonce));
        c.updateAAD(about);
        return c;
    }

    /** The sealed bytes, which begin with what makes them one of a kind. */
    static byte[] seal(JSONObject head, byte[] body, int size, byte[] key, byte[] about) throws GeneralSecurityException {
        byte[] says = head.toString().getBytes(StandardCharsets.UTF_8);
        ByteBuffer plain = ByteBuffer.allocate(4 + says.length + size);
        plain.putInt(says.length).put(says).put(body, 0, size);
        byte[] nonce = new byte[NONCE];
        RANDOM.nextBytes(nonce);
        byte[] out = cipher(Cipher.ENCRYPT_MODE, key, nonce, about).doFinal(plain.array());
        return ByteBuffer.allocate(NONCE + out.length).put(nonce).put(out).array();
    }

    static Sealed open(byte[] sealed, byte[] key, byte[] about) throws GeneralSecurityException {
        if (sealed.length < NONCE) throw new GeneralSecurityException("too short");
        byte[] nonce = java.util.Arrays.copyOf(sealed, NONCE);
        ByteBuffer plain = ByteBuffer.wrap(cipher(Cipher.DECRYPT_MODE, key, nonce, about).doFinal(sealed, NONCE, sealed.length - NONCE));
        int count = plain.remaining() < 4 ? -1 : plain.getInt();
        if (count < 0 || count > plain.remaining()) throw new GeneralSecurityException("not as it should be");
        byte[] head = new byte[count];
        plain.get(head);
        byte[] body = new byte[plain.remaining()];
        plain.get(body);
        try {
            return new Sealed(new JSONObject(new String(head, StandardCharsets.UTF_8)), body);
        } catch (JSONException e) {
            throw new GeneralSecurityException(e);
        }
    }
}
