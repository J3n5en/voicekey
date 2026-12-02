package android.content;

/** 假剪贴板数据 */
public class ClipData {
    private final String text;

    private ClipData(String text) {
        this.text = text;
    }

    public static ClipData newPlainText(CharSequence label, CharSequence text) {
        return new ClipData(text.toString());
    }

    public String getText() {
        return text;
    }
}
