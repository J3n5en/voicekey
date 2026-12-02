package android.content;

/** 假剪贴板：只保留最近一次写入的正文 */
public class ClipboardManager {
    public static String primary = null;

    public void setPrimaryClip(ClipData clip) {
        primary = clip.getText();
    }
}
