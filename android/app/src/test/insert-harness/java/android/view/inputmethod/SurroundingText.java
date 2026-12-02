package android.view.inputmethod;

/**
 * 假读回结果：选区偏移相对于返回的正文，与真机一致。
 *
 * Fake read-back. Selection offsets are relative to the returned text, as on device.
 */
public class SurroundingText {
    private final CharSequence text;
    private final int selectionStart;
    private final int selectionEnd;

    public SurroundingText(CharSequence text, int selectionStart, int selectionEnd) {
        this.text = text;
        this.selectionStart = selectionStart;
        this.selectionEnd = selectionEnd;
    }

    public CharSequence getText() {
        return text;
    }

    public int getSelectionStart() {
        return selectionStart;
    }

    public int getSelectionEnd() {
        return selectionEnd;
    }
}
