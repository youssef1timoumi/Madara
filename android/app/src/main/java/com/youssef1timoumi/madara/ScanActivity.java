package com.youssef1timoumi.madara;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.ImageFormat;
import android.graphics.Matrix;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Size;
import android.view.Gravity;
import android.view.Surface;
import android.view.TextureView;
import android.widget.FrameLayout;
import android.widget.TextView;

import com.google.zxing.BinaryBitmap;
import com.google.zxing.NotFoundException;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.ReaderException;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;

import java.nio.ByteBuffer;
import java.util.Arrays;

/** Reads the code on the computer's screen. The pictures don't leave this screen. */
public final class ScanActivity extends Activity implements TextureView.SurfaceTextureListener {
    static final String CODE = "code";

    private TextureView view;
    private TextView hint;
    private HandlerThread thread;
    private Handler handler;
    private CameraDevice camera;
    private ImageReader reader;
    private Size size;
    private int turned;
    private boolean found, opening, asked;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        asked = state != null;
        FrameLayout all = new FrameLayout(this);
        all.setBackgroundColor(0xFF000000);
        view = new TextureView(this);
        view.setSurfaceTextureListener(this);
        all.addView(view);
        FrameLayout over = new FrameLayout(this);
        Ui.inside(over, 30);
        hint = Ui.text(this, "Point at the code on your computer", 15, 0xFFFFFFFF, true);
        hint.setBackground(Ui.round(this, 0xCC1C1C1C, 24));
        hint.setGravity(Gravity.CENTER);
        hint.setPadding(Ui.dp(this, 18), Ui.dp(this, 12), Ui.dp(this, 18), Ui.dp(this, 12));
        over.addView(hint, new FrameLayout.LayoutParams(Ui.WRAP, Ui.WRAP, Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL));
        all.addView(over);
        setContentView(all);
    }

    @Override
    protected void onResume() {
        super.onResume();
        thread = new HandlerThread("camera");
        thread.start();
        handler = new Handler(thread.getLooper());
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            hint.setText("Point at the code on your computer");
            hint.setOnClickListener(null);
            open();
        } else if (!asked) {
            asked = true;
            requestPermissions(new String[] {Manifest.permission.CAMERA}, 1);
        } else {
            hint.setText("Madara needs the camera to read the code.\nTap here to allow it.");
            hint.setOnClickListener(v -> startActivity(new Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    android.net.Uri.fromParts("package", getPackageName(), null))));
        }
    }

    @Override
    protected void onPause() {
        super.onPause();
        synchronized (this) {
            if (camera != null) camera.close();
            if (reader != null) reader.close();
            camera = null;
            reader = null;
            opening = false;
        }
        thread.quitSafely();
    }

    private void fail() {
        runOnUiThread(() -> hint.setText("The camera can't be opened. Another app may be using it."));
    }

    @SuppressLint("MissingPermission")
    private synchronized void open() {
        if (opening || !view.isAvailable() || checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) return;
        CameraManager all = (CameraManager) getSystemService(Context.CAMERA_SERVICE);
        try {
            String best = null;
            for (String id : all.getCameraIdList()) {
                Integer facing = all.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING);
                if (best == null || facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) {
                    best = id;
                    if (facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) break;
                }
            }
            if (best == null) {
                fail();
                return;
            }
            CameraCharacteristics about = all.getCameraCharacteristics(best);
            StreamConfigurationMap map = about.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            Integer angle = about.get(CameraCharacteristics.SENSOR_ORIENTATION);
            turned = angle == null ? 90 : angle;
            size = fitting(map == null ? null : map.getOutputSizes(ImageFormat.YUV_420_888));
            reader = ImageReader.newInstance(size.getWidth(), size.getHeight(), ImageFormat.YUV_420_888, 2);
            reader.setOnImageAvailableListener(this::read, handler);
            opening = true;
            fit();
            all.openCamera(best, new CameraDevice.StateCallback() {
                @Override
                public void onOpened(CameraDevice opened) {
                    start(opened);
                }

                @Override
                public void onDisconnected(CameraDevice gone) {
                    gone.close();
                }

                @Override
                public void onError(CameraDevice gone, int error) {
                    gone.close();
                    fail();
                }
            }, handler);
        } catch (CameraAccessException | RuntimeException e) {
            fail();
        }
    }

    /** Sharp enough for a code, and quick to read. */
    private static Size fitting(Size[] all) {
        Size best = null;
        for (Size s : all == null ? new Size[0] : all) {
            long off = Math.abs((long) s.getWidth() * s.getHeight() - 1280 * 720);
            if (best == null || off < Math.abs((long) best.getWidth() * best.getHeight() - 1280 * 720)) best = s;
        }
        return best == null ? new Size(640, 480) : best;
    }

    private synchronized void start(CameraDevice opened) {
        if (!opening || reader == null) {
            opened.close();
            return;
        }
        camera = opened;
        try {
            SurfaceTexture texture = view.getSurfaceTexture();
            if (texture == null) return;
            texture.setDefaultBufferSize(size.getWidth(), size.getHeight());
            Surface shown = new Surface(texture);
            CaptureRequest.Builder ask = opened.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            ask.addTarget(shown);
            ask.addTarget(reader.getSurface());
            ask.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
            opened.createCaptureSession(Arrays.asList(shown, reader.getSurface()), new CameraCaptureSession.StateCallback() {
                @Override
                public void onConfigured(CameraCaptureSession session) {
                    try {
                        session.setRepeatingRequest(ask.build(), null, handler);
                    } catch (CameraAccessException | IllegalStateException e) {
                        // It was closed meanwhile.
                    }
                }

                @Override
                public void onConfigureFailed(CameraCaptureSession session) {
                    fail();
                }
            }, handler);
        } catch (CameraAccessException | RuntimeException e) {
            fail();
        }
    }

    private void read(ImageReader from) {
        byte[] light;
        int w, h;
        try (Image image = from.acquireLatestImage()) {
            if (image == null || found) return;
            Image.Plane plane = image.getPlanes()[0];
            ByteBuffer bytes = plane.getBuffer();
            w = image.getWidth();
            h = image.getHeight();
            light = new byte[w * h];
            for (int y = 0; y < h; y++) {
                bytes.position(y * plane.getRowStride());
                bytes.get(light, y * w, w);
            }
        } catch (IllegalStateException e) {
            return;
        }
        String text;
        try {
            text = code(light, w, h);
        } catch (ReaderException e) {
            return;
        }
        found = true;
        runOnUiThread(() -> {
            setResult(RESULT_OK, new Intent().putExtra(CODE, text));
            finish();
        });
    }

    /** What a QR code in a grey picture says. */
    static String code(byte[] light, int w, int h) throws ReaderException {
        PlanarYUVLuminanceSource source = new PlanarYUVLuminanceSource(light, w, h, 0, 0, w, h, false);
        try {
            return new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(source))).getText();
        } catch (ArrayIndexOutOfBoundsException e) {
            throw NotFoundException.getNotFoundInstance();
        }
    }

    /** The picture fills the screen and isn't stretched. */
    private void fit() {
        float w = view.getWidth(), h = view.getHeight();
        if (size == null || w == 0 || h == 0) return;
        int screen = getDisplayTurned();
        boolean across = (turned - screen + 360) % 180 != 0;
        float pw = across ? size.getHeight() : size.getWidth(), ph = across ? size.getWidth() : size.getHeight();
        float scale = Math.max(w / pw, h / ph);
        Matrix m = new Matrix();
        if (screen % 180 == 0) {
            m.setScale(pw * scale / w, ph * scale / h, w / 2, h / 2);
            if (screen == 180) m.postRotate(180, w / 2, h / 2);
        } else {
            // On its side, the picture comes turned with the phone.
            m.setScale(ph * scale / w, pw * scale / h, w / 2, h / 2);
            m.postRotate(-screen, w / 2, h / 2);
        }
        view.setTransform(m);
    }

    private int getDisplayTurned() {
        return getWindowManager().getDefaultDisplay().getRotation() * 90;
    }

    @Override
    public void onSurfaceTextureAvailable(SurfaceTexture t, int w, int h) {
        open();
    }

    @Override
    public void onSurfaceTextureSizeChanged(SurfaceTexture t, int w, int h) {
        fit();
    }

    @Override
    public boolean onSurfaceTextureDestroyed(SurfaceTexture t) {
        return true;
    }

    @Override
    public void onSurfaceTextureUpdated(SurfaceTexture t) {}
}
