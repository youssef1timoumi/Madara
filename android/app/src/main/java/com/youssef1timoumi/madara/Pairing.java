package com.youssef1timoumi.madara;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Locale;

/** What the QR code says: the key only the two know, and where the computer may be found. */
final class Pairing {
    /** Where Madara may listen when its port was taken. The same are in src/link.rs. */
    static final int[] PORTS = {41837, 35291, 28461, 21739};
    private static final String START = "madara://pair/";
    private static final int MOST = 8;

    final byte[] key;
    final int port;
    final List<String> hosts;
    final String name;

    Pairing(byte[] key, int port, List<String> hosts, String name) {
        this.key = key;
        this.port = port;
        this.hosts = hosts;
        this.name = name;
    }

    /** From "madara://pair/key/port/host/host", or null if it's something else. */
    static Pairing read(String text) {
        if (text == null || !text.toLowerCase(Locale.ROOT).startsWith(START)) return null;
        String[] parts = text.substring(START.length()).split("/");
        if (parts.length < 3) return null;
        byte[] key = base32(parts[0]);
        int port;
        try {
            port = Integer.parseInt(parts[1]);
        } catch (NumberFormatException e) {
            return null;
        }
        if (key == null || key.length != 32 || port < 1 || port > 65535) return null;
        List<String> hosts = new ArrayList<>();
        for (int i = 2; i < parts.length && hosts.size() < MOST; i++) {
            String host = parts[i].toLowerCase(Locale.ROOT);
            if (near(host)) hosts.add(host);
        }
        return hosts.isEmpty() ? null : new Pairing(key, port, hosts, "Your computer");
    }

    /** Where it can be found now, and after that where it was: that may be its address at home. */
    Pairing moved(int port, String name, List<String> now) {
        List<String> all = new ArrayList<>();
        for (String h : now) if (near(h) && !all.contains(h)) all.add(h);
        for (String h : hosts) if (!all.contains(h)) all.add(h);
        return new Pairing(key, port, all.subList(0, Math.min(MOST, all.size())), name);
    }

    boolean same(Pairing other) {
        return other != null && port == other.port && name.equals(other.name) && hosts.equals(other.hosts) && Arrays.equals(key, other.key);
    }

    /** Only the home network and Tailscale's: a code from elsewhere can't send files away. */
    static boolean near(String host) {
        if (host.endsWith(".local")) return host.matches("[a-z0-9-]+\\.local");
        if (!host.matches("\\d{1,3}(\\.\\d{1,3}){3}")) return false;
        String[] parts = host.split("\\.");
        int[] n = new int[4];
        for (int i = 0; i < 4; i++) {
            n[i] = Integer.parseInt(parts[i]);
            if (n[i] > 255) return false;
        }
        switch (n[0]) {
            case 10:
            case 127:
                return true;
            case 192:
                return n[1] == 168;
            case 172:
                return n[1] >= 16 && n[1] < 32;
            case 100:
                return n[1] >= 64 && n[1] < 128;
            default:
                return false;
        }
    }

    static byte[] base32(String text) {
        byte[] out = new byte[text.length() * 5 / 8];
        int bits = 0, count = 0, at = 0;
        for (char c : text.toUpperCase(Locale.ROOT).toCharArray()) {
            int value = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".indexOf(c);
            if (value < 0) return null;
            bits = (bits << 5 | value) & 0xFFFF;
            count += 5;
            if (count >= 8) {
                count -= 8;
                out[at++] = (byte) (bits >> count);
            }
        }
        return out;
    }

    String keep() {
        StringBuilder hex = new StringBuilder();
        for (byte b : key) hex.append(String.format(Locale.ROOT, "%02x", b));
        try {
            return new JSONObject().put("key", hex.toString()).put("port", port).put("name", name).put("hosts", new JSONArray(hosts)).toString();
        } catch (JSONException e) {
            throw new IllegalStateException(e);
        }
    }

    static Pairing kept(String text) {
        try {
            JSONObject all = new JSONObject(text);
            String hex = all.getString("key");
            byte[] key = new byte[32];
            for (int i = 0; i < 32; i++) key[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
            return new Pairing(key, all.getInt("port"), strings(all.optJSONArray("hosts")), all.getString("name"));
        } catch (JSONException | RuntimeException e) {
            return null;
        }
    }

    static List<String> strings(JSONArray all) {
        List<String> out = new ArrayList<>();
        for (int i = 0; all != null && i < all.length(); i++) out.add(all.optString(i));
        return out;
    }
}
