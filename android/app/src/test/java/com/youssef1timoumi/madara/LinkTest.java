package com.youssef1timoumi.madara;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertThrows;
import static org.junit.Assert.assertTrue;
import static org.junit.Assume.assumeNotNull;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.common.BitMatrix;
import com.google.zxing.qrcode.QRCodeWriter;

import org.json.JSONObject;
import org.junit.Test;

import java.io.File;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;

public class LinkTest {
    private static final String KEY = "AAAQEAYEAUDAOCAJBIFQYDIOB4IBCEQTCQKRMFYYDENBWHA5DYPQ";
    private static final String CODE = "madara://pair/" + KEY + "/41837/192.168.1.20/MY-PC.LOCAL";

    private static byte[] key() {
        byte[] key = new byte[32];
        for (int i = 0; i < 32; i++) key[i] = (byte) i;
        return key;
    }

    @Test
    public void readsTheCode() {
        Pairing p = Pairing.read(CODE);
        assertArrayEquals(key(), p.key);
        assertEquals(41837, p.port);
        assertEquals(Arrays.asList("192.168.1.20", "my-pc.local"), p.hosts);
        assertTrue(p.same(Pairing.kept(p.keep())));
        assertNull(Pairing.kept(""));
        assertNull(Pairing.kept("{\"key\":\"zz\"}"));
    }

    @Test
    public void refusesOtherCodes() {
        for (String bad : new String[] {null, "https://example.com", "madara://pair/", "madara://pair/ABC/1/192.168.1.2", "madara://pair/" + KEY + "/0/192.168.1.2",
                "madara://pair/" + KEY + "/41837/8.8.8.8", "madara://pair/" + KEY + "/41837/evil.com", "madara://pair/" + KEY + "/41837/a@b.local"}) {
            assertNull(bad, Pairing.read(bad));
        }
    }

    @Test
    public void onlyNearHosts() {
        for (String host : new String[] {"10.0.0.1", "172.16.0.1", "100.64.0.1", "a-b.local"}) assertTrue(host, Pairing.near(host));
        for (String host : new String[] {"172.32.0.1", "100.1.1.1", "1.2.3", "1.2.3.4.5", ".local", "192.168.1.1.evil.com", "192.168..1", "192.168.1.999", "10.0.0.1\n"}) {
            assertFalse(host, Pairing.near(host));
        }
    }

    @Test
    public void keepsWhereItWas() {
        Pairing p = Pairing.read(CODE).moved(35291, "PC", Arrays.asList("192.168.1.77", "8.8.8.8", "my-pc.local"));
        assertEquals(Arrays.asList("192.168.1.77", "my-pc.local", "192.168.1.20"), p.hosts);
        assertEquals("PC", p.name);
        assertEquals(35291, p.port);
    }

    /** The same bytes are in the test of src/link.rs, and in the iPhone app's. */
    @Test
    public void sealedAsTheComputerDoes() throws Exception {
        String hex = "000102030405060708090a0b89fb080d5235ca3095b91d9ff16e7a41b400db8232111d5add5844b293d0410ce121e970fd65";
        byte[] sealed = new byte[hex.length() / 2];
        for (int i = 0; i < sealed.length; i++) sealed[i] = (byte) Integer.parseInt(hex.substring(2 * i, 2 * i + 2), 16);
        Sealed open = Sealed.open(sealed, key(), Sealed.ASKS);
        assertEquals("list", open.head.getString("op"));
        assertEquals("piece", new String(open.body, StandardCharsets.UTF_8));
        assertThrows(Exception.class, () -> Sealed.open(sealed, key(), Sealed.SAYS));
        byte[] mine = Sealed.seal(new JSONObject().put("op", "x"), new byte[] {1, 2, 3, 4}, 3, key(), Sealed.SAYS);
        assertArrayEquals(new byte[] {1, 2, 3}, Sealed.open(mine, key(), Sealed.SAYS).body);
    }

    @Test
    public void seesTheCode() throws Exception {
        int w = 1280, h = 720;
        BitMatrix code = new QRCodeWriter().encode(CODE, BarcodeFormat.QR_CODE, 300, 300);
        byte[] light = new byte[w * h];
        Arrays.fill(light, (byte) 70);
        // Turned, as a phone's camera has it.
        for (int y = 0; y < 300; y++) for (int x = 0; x < 300; x++) light[(200 + x) * w + 500 + y] = (byte) (code.get(x, y) ? 30 : 220);
        assertEquals(CODE, ScanActivity.code(light, w, h));
    }

    /** With a real Madara: MADARA_CODE is what its QR code says. */
    @Test
    public void live() throws Exception {
        String code = System.getenv("MADARA_CODE");
        assumeNotNull(code);
        Job job = new Job();
        Computer computer = new Computer(Pairing.read(code), "Test phone");
        Pairing pairing = computer.hello(job);
        assertNotEquals("Your computer", pairing.name);
        Path folder = Files.createTempDirectory("madara");
        ExecutorService other = Executors.newCachedThreadPool();
        Path file = folder.resolve("a");
        byte[] data = new byte[5_300_000];
        for (int i = 0; i < data.length; i++) data[i] = (byte) (i * 31 ^ i >> 9);
        Files.write(file, data);
        Computer.Shelf before = computer.list(null, job);
        // It hears of it while it waits.
        Future<Computer.Shelf> heard = other.submit((Callable<Computer.Shelf>) () -> computer.list(before.rev, new Job()));
        List<Double> parts = Collections.synchronizedList(new ArrayList<>());
        send(computer, file, "From the phone 🎉.bin", new Job() {
            @Override
            void part(double part) {
                parts.add(part);
            }
        });
        assertEquals(1.0, parts.get(parts.size() - 1), 0);
        assertTrue(heard.get().rev > before.rev);
        Shared item = null;
        for (Shared s : computer.list(null, job).items) if (s.name.startsWith("From the phone")) item = s;
        assertNotNull(item);
        assertTrue(item.mine);
        File back = folder.resolve("b").toFile();
        computer.fetch(item, back, job);
        assertArrayEquals(data, Files.readAllBytes(back.toPath()));
        // A text, which is known by how it begins.
        String copied = "https://example.com/é?a=b";
        Files.write(file, copied.getBytes(StandardCharsets.UTF_8));
        try (FileChannel in = FileChannel.open(file, StandardOpenOption.READ)) {
            computer.send(in, "Text.txt", Computer.newId(), true, job);
        }
        Shared text = computer.list(null, job).items.get(0);
        assertTrue(text.isLink() && text.mine && !item.text);
        assertEquals(copied, text.name);
        computer.fetch(text, back, job);
        assertArrayEquals(copied.getBytes(StandardCharsets.UTF_8), Files.readAllBytes(back.toPath()));
        // An empty one, too.
        Files.write(file, new byte[0]);
        send(computer, file, "empty.txt", job);
        for (Shared s : computer.list(null, job).items) if (s.mine) computer.remove(s.id, job);
        for (Shared s : computer.list(null, job).items) assertFalse(s.mine);
        // What waits can be stopped.
        Job waits = new Job();
        long rev = computer.list(null, job).rev;
        Future<Trouble> stopped = other.submit(() -> assertThrows(Trouble.class, () -> computer.list(rev, waits)));
        Thread.sleep(500);
        long start = System.nanoTime();
        waits.stop();
        assertEquals(Trouble.Kind.STOPPED, stopped.get().kind);
        assertTrue(System.nanoTime() - start < 3_000_000_000L);
        // Another key is of no use.
        byte[] wrong = new byte[32];
        Arrays.fill(wrong, (byte) 7);
        Computer stranger = new Computer(new Pairing(wrong, pairing.port, pairing.hosts, "x"), "x");
        assertEquals(Trouble.Kind.UNLINKED, assertThrows(Trouble.class, () -> stranger.hello(new Job())).kind);
        // Somewhere else, it's found at its other ports and addresses.
        List<String> hosts = new ArrayList<>(pairing.hosts);
        hosts.add(0, "10.255.255.1");
        assertEquals(pairing.port, new Computer(new Pairing(pairing.key, 9, hosts, "x"), "Test phone").hello(new Job()).port);
        other.shutdownNow();
    }

    private static void send(Computer to, Path file, String name, Job job) throws Exception {
        try (FileChannel in = FileChannel.open(file, StandardOpenOption.READ)) {
            to.send(in, name, Computer.newId(), false, job);
        }
    }
}
