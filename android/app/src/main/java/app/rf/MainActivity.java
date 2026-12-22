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
  protected void onCreate(Bundle s) {
    super.onCreate(s);
    StrictMode.setVmPolicy(new StrictMode.VmPolicy.Builder().build());
    w = new WebView(this);
    w.getSettings().setJavaScriptEnabled(true);
    w.getSettings().setDomStorageEnabled(true);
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
