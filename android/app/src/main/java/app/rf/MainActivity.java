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
    w = new WebView(this);
    w.getSettings().setJavaScriptEnabled(true);
    w.getSettings().setDomStorageEnabled(true);
    w.getSettings().setAllowFileAccess(true);
    w.setWebChromeClient(new WebChromeClient());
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
    if (!"app.rf.INSTALL".equals(i.getAction())) return;
    int st = i.getIntExtra(android.content.pm.PackageInstaller.EXTRA_STATUS, -999);
    if (st == android.content.pm.PackageInstaller.STATUS_PENDING_USER_ACTION) startActivity((Intent) i.getParcelableExtra(Intent.EXTRA_INTENT));
    else say(st == android.content.pm.PackageInstaller.STATUS_SUCCESS ? "Installed" : "Install failed: " + i.getStringExtra(android.content.pm.PackageInstaller.EXTRA_STATUS_MESSAGE));
  }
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
