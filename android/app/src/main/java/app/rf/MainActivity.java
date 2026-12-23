package app.rf;
import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.*;
import android.provider.Settings;
import android.webkit.*;
import java.io.File;

public class MainActivity extends Activity {
  static { System.loadLibrary("rfandroid"); }
  static native String nativeOp(String k, String a, String b);
  WebView w;
  final java.util.concurrent.ExecutorService queue = java.util.concurrent.Executors.newSingleThreadExecutor();
  @JavascriptInterface public void job(String k, String a, String b) {
    queue.execute(() -> { String r = nativeOp(k, a, b); w.post(() -> w.evaluateJavascript("done(" + r + ")", null)); });
  }
  protected void onCreate(Bundle s) {
    super.onCreate(s);
    StrictMode.setVmPolicy(new StrictMode.VmPolicy.Builder().build());
    take(getIntent());
    w = new WebView(this);
    w.getSettings().setJavaScriptEnabled(true);
    w.getSettings().setDomStorageEnabled(true);
    w.getSettings().setAllowFileAccess(true);
    w.setWebChromeClient(new WebChromeClient());
    w.setWebViewClient(new WebViewClient() {
      @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest q) {
        if (!"thumb.local".equals(q.getUrl().getHost())) return null;
        File f = new File(q.getUrl().getPath());
        try {
          android.graphics.Bitmap b = null;
          if (f.getName().toLowerCase().matches(".*\\.(mp4|mkv|webm|3gp|mov|avi)")) {
            android.media.MediaMetadataRetriever m = new android.media.MediaMetadataRetriever();
            try {
              m.setDataSource(f.getPath());
              b = m.getScaledFrameAtTime(10000000, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 256, 256);
              if (b == null) b = m.getScaledFrameAtTime(-1, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 256, 256);
            } finally { m.release(); }
          } else b = android.media.ThumbnailUtils.createImageThumbnail(f, new android.util.Size(192, 192), null);
          java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
          b.compress(android.graphics.Bitmap.CompressFormat.JPEG, 80, o);
          return new WebResourceResponse("image/jpeg", null, new java.io.ByteArrayInputStream(o.toByteArray()));
        } catch (Throwable e) { return new WebResourceResponse("image/jpeg", null, new java.io.ByteArrayInputStream(new byte[0])); }
      }
    });
    w.addJavascriptInterface(this, "rf");
    setContentView(w);
    w.loadUrl("file:///android_asset/index.html");
    if (!Environment.isExternalStorageManager())
      startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName())));
  }
  protected void onResume() { super.onResume(); w.evaluateJavascript("window.load&&load()", null); }
  public void onBackPressed() { w.evaluateJavascript("back()", r -> { if (!"true".equals(r)) finish(); }); }
  @JavascriptInterface public String op(String k, String a, String b) { return nativeOp(k, a, b); }
  @JavascriptInterface public String root() { return Environment.getExternalStorageDirectory().getPath(); }
  @JavascriptInterface public String space() { File f = Environment.getExternalStorageDirectory(); return f.getUsableSpace() + "," + f.getTotalSpace(); }
  @JavascriptInterface public String apkList(String path) {
    try (java.util.zip.ZipFile z = new java.util.zip.ZipFile(path)) {
      org.json.JSONArray out = new org.json.JSONArray();
      String abi = Build.SUPPORTED_ABIS[0].replace('-', '_');
      for (java.util.zip.ZipEntry e : java.util.Collections.list(z.entries())) {
        String n = e.getName();
        if (!n.endsWith(".apk")) continue;
        boolean otherAbi = n.matches(".*(arm64_v8a|armeabi|x86).*") && !n.matches(".*" + abi + "([.\\-].*)");
        out.put(new org.json.JSONObject().put("n", n).put("on", !otherAbi && !n.startsWith("standalones/") && !n.equals("universal.apk")));
      }
      return out.toString();
    } catch (Exception e) { return "[]"; }
  }
  void say(String m) { w.post(() -> w.evaluateJavascript("alert(" + org.json.JSONObject.quote(m) + ")", null)); }
  void put(android.content.pm.PackageInstaller.Session s, String name, java.io.InputStream in, long size) throws java.io.IOException {
    try (java.io.InputStream i = in; java.io.OutputStream o = s.openWrite(name, 0, size)) { i.transferTo(o); s.fsync(o); }
  }
  @JavascriptInterface public void install(String path, String names) {
    if (!getPackageManager().canRequestPackageInstalls()) {
      startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName())));
      return;
    }
    queue.execute(() -> {
      android.content.pm.PackageInstaller pi = getPackageManager().getPackageInstaller();
      try {
        int id = pi.createSession(new android.content.pm.PackageInstaller.SessionParams(android.content.pm.PackageInstaller.SessionParams.MODE_FULL_INSTALL));
        try (android.content.pm.PackageInstaller.Session s = pi.openSession(id)) {
          if (names.isEmpty()) put(s, "base.apk", new java.io.FileInputStream(path), new File(path).length());
          else try (java.util.zip.ZipFile z = new java.util.zip.ZipFile(path)) {
            int k = 0;
            for (String n : names.split("\n")) { java.util.zip.ZipEntry e = z.getEntry(n); put(s, (k++) + ".apk", z.getInputStream(e), e.getSize()); }
            File obb = new File(Environment.getExternalStorageDirectory(), "Android/obb");
            for (java.util.zip.ZipEntry e : java.util.Collections.list(z.entries())) {
              if (!e.getName().endsWith(".obb") || !e.getName().startsWith("Android/obb/")) continue;
              File t = new File(Environment.getExternalStorageDirectory(), e.getName());
              if (!t.getCanonicalPath().startsWith(obb.getCanonicalPath() + "/")) continue;
              t.getParentFile().mkdirs();
              try (java.io.InputStream i = z.getInputStream(e); java.io.OutputStream o = new java.io.FileOutputStream(t)) { i.transferTo(o); }
            }
          }
          Intent back = new Intent(this, MainActivity.class).setAction("app.rf.INSTALL");
          s.commit(android.app.PendingIntent.getActivity(this, id, back, android.app.PendingIntent.FLAG_UPDATE_CURRENT | android.app.PendingIntent.FLAG_MUTABLE).getIntentSender());
        } catch (Exception e) { pi.abandonSession(id); throw e; }
      } catch (Exception e) { say("Install failed: " + e.getMessage()); }
    });
  }
  protected void onNewIntent(Intent i) {
    super.onNewIntent(i);
    take(i);
    if (!"app.rf.INSTALL".equals(i.getAction())) return;
    int st = i.getIntExtra(android.content.pm.PackageInstaller.EXTRA_STATUS, -999);
    if (st == android.content.pm.PackageInstaller.STATUS_PENDING_USER_ACTION) startActivity((Intent) i.getParcelableExtra(Intent.EXTRA_INTENT));
    else say(st == android.content.pm.PackageInstaller.STATUS_SUCCESS ? "Installed" : "Install failed: " + i.getStringExtra(android.content.pm.PackageInstaller.EXTRA_STATUS_MESSAGE));
  }
  final java.util.List<Uri> incoming = new java.util.ArrayList<>();
  void take(Intent i) {
    String a = i.getAction();
    if (!Intent.ACTION_SEND.equals(a) && !Intent.ACTION_SEND_MULTIPLE.equals(a)) return;
    incoming.clear();
    android.content.ClipData c = i.getClipData();
    if (c != null) for (int k = 0; k < c.getItemCount(); k++) { Uri u = c.getItemAt(k).getUri(); if (u != null && "content".equals(u.getScheme())) incoming.add(u); }
  }
  @JavascriptInterface public int pending() { return incoming.size(); }
  @JavascriptInterface public void save(String dir) {
    java.util.List<Uri> list = new java.util.ArrayList<>(incoming);
    incoming.clear();
    queue.execute(() -> {
      int ok = 0;
      for (Uri u : list) {
        String name = "shared";
        try (android.database.Cursor c = getContentResolver().query(u, new String[]{"_display_name"}, null, null, null)) {
          if (c != null && c.moveToFirst() && c.getString(0) != null) name = new File(c.getString(0)).getName();
        } catch (Exception e) {}
        File f = new File(dir, name);
        for (int k = 1; f.exists(); k++) f = new File(dir, k + "-" + name);
        try (java.io.InputStream in = getContentResolver().openInputStream(u); java.io.OutputStream out = new java.io.FileOutputStream(f)) { in.transferTo(out); ok++; }
        catch (Exception e) {}
      }
      say("Saved " + ok + " of " + list.size());
      w.post(() -> w.evaluateJavascript("load()", null));
    });
  }
  @JavascriptInterface public String pdf(String path, int n) {
    try (ParcelFileDescriptor fd = ParcelFileDescriptor.open(new File(path), ParcelFileDescriptor.MODE_READ_ONLY);
         android.graphics.pdf.PdfRenderer r = new android.graphics.pdf.PdfRenderer(fd);
         android.graphics.pdf.PdfRenderer.Page p = r.openPage(n)) {
      android.graphics.Bitmap b = android.graphics.Bitmap.createBitmap(1200, Math.min(4000, 1200 * p.getHeight() / p.getWidth()), android.graphics.Bitmap.Config.ARGB_8888);
      b.eraseColor(-1);
      p.render(b, null, null, android.graphics.pdf.PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY);
      java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
      b.compress(android.graphics.Bitmap.CompressFormat.PNG, 100, o);
      return r.getPageCount() + "," + android.util.Base64.encodeToString(o.toByteArray(), android.util.Base64.NO_WRAP);
    } catch (Exception e) { return ""; }
  }
  @JavascriptInterface public void wallpaper(String path) {
    queue.execute(() -> {
      try (java.io.InputStream in = new java.io.FileInputStream(path)) { android.app.WallpaperManager.getInstance(this).setStream(in); say("Wallpaper set"); }
      catch (Exception e) { say("Failed: " + e.getMessage()); }
    });
  }
  @JavascriptInterface public void ringtone(String path) {
    if (!Settings.System.canWrite(this)) {
      startActivity(new Intent(Settings.ACTION_MANAGE_WRITE_SETTINGS, Uri.parse("package:" + getPackageName())));
      return;
    }
    android.media.MediaScannerConnection.scanFile(this, new String[]{path}, null, (p, u) -> {
      if (u == null) { say("Android could not add this file"); return; }
      android.media.RingtoneManager.setActualDefaultRingtoneUri(this, android.media.RingtoneManager.TYPE_RINGTONE, u);
      say("Ringtone set");
    });
  }
  @JavascriptInterface public String share(String paths) {
    stopShare();
    try {
      String ip = null;
      for (java.net.NetworkInterface n : java.util.Collections.list(java.net.NetworkInterface.getNetworkInterfaces()))
        for (java.net.InetAddress a : java.util.Collections.list(n.getInetAddresses()))
          if (a instanceof java.net.Inet4Address && a.isSiteLocalAddress() && (ip == null || n.getName().startsWith("wlan"))) ip = a.getHostAddress();
      if (ip == null) return "";
      return new org.json.JSONObject(nativeOp("share", paths, ip)).getString("url");
    } catch (Exception e) { return ""; }
  }
  @JavascriptInterface public void stopShare() { nativeOp("stopshare", "", ""); }
  protected void onDestroy() { stopShare(); super.onDestroy(); }
  @JavascriptInterface public void send(String paths) {
    java.util.ArrayList<Uri> u = new java.util.ArrayList<>();
    for (String p : paths.split("\n")) if (new File(p).isFile()) u.add(Uri.fromFile(new File(p)));
    if (u.isEmpty()) return;
    Intent i = new Intent(Intent.ACTION_SEND_MULTIPLE).setType("*/*").putParcelableArrayListExtra(Intent.EXTRA_STREAM, u);
    startActivity(Intent.createChooser(i, "Send"));
  }
  @JavascriptInterface public void open(String p) {
    String ext = p.substring(p.lastIndexOf('.') + 1).toLowerCase();
    String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
    try { startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.fromFile(new File(p)), type == null ? "*/*" : type)); }
    catch (Exception e) {}
  }
}
