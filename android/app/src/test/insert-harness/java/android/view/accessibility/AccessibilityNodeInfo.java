package android.view.accessibility;

import android.os.Bundle;

import java.util.ArrayList;
import java.util.List;

/**
 * 假输入框：正文、选区、能否整体写回与能否粘贴都可控；refresh 返回 false 表示控件已被销毁。
 *
 * Fake editable. Text, selection, writability and paste support are scriptable, and refresh()
 * returning false models a view that has been destroyed.
 */
public class AccessibilityNodeInfo {
    public static final int ACTION_SET_TEXT = 0x00200000;
    public static final int ACTION_SET_SELECTION = 0x00020000;
    public static final int ACTION_PASTE = 0x00004000;
    public static final String ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE =
            "android.view.accessibility.action.ARGUMENT_TEXT";
    public static final String ACTION_ARGUMENT_SELECTION_START_INT =
            "android.view.accessibility.action.ARGUMENT_SELECTION_START";
    public static final String ACTION_ARGUMENT_SELECTION_END_INT =
            "android.view.accessibility.action.ARGUMENT_SELECTION_END";

    /** 所有落进输入框的正文，按顺序；空表示没有任何文字进去 */
    public static final List<String> writes = new ArrayList<>();

    private CharSequence text;
    private CharSequence hint;
    private boolean showingHint;
    private int selectionStart;
    private int selectionEnd;
    private CharSequence packageName;

    /** 节点是否还有效 */
    public boolean alive = true;
    /** 是否接受整体写回 */
    public boolean acceptsText = true;
    /** 粘贴进来会变成的文字；null 表示不接受粘贴 */
    public String paste = null;

    public CharSequence getText() {
        return text;
    }

    public void setText(CharSequence value) {
        text = value;
    }

    public CharSequence getHintText() {
        return hint;
    }

    public void setHintText(CharSequence value) {
        hint = value;
    }

    public boolean isShowingHintText() {
        return showingHint;
    }

    public void setShowingHintText(boolean value) {
        showingHint = value;
    }

    public int getTextSelectionStart() {
        return selectionStart;
    }

    public void setTextSelectionStart(int value) {
        selectionStart = value;
    }

    public int getTextSelectionEnd() {
        return selectionEnd;
    }

    public void setTextSelectionEnd(int value) {
        selectionEnd = value;
    }

    public CharSequence getPackageName() {
        return packageName;
    }

    public void setPackageName(CharSequence value) {
        packageName = value;
    }

    public boolean refresh() {
        return alive;
    }

    public boolean performAction(int action) {
        return performAction(action, null);
    }

    public boolean performAction(int action, Bundle args) {
        if (!alive) {
            return false;
        }
        if (action == ACTION_SET_TEXT) {
            if (!acceptsText || args == null) {
                return false;
            }
            CharSequence value = args.getCharSequence(ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
            if (value == null) {
                return false;
            }
            write(value.toString(), value.length());
            return true;
        }
        if (action == ACTION_SET_SELECTION) {
            if (args == null) {
                return false;
            }
            selectionStart = args.getInt(ACTION_ARGUMENT_SELECTION_START_INT);
            selectionEnd = args.getInt(ACTION_ARGUMENT_SELECTION_END_INT);
            return true;
        }
        if (action == ACTION_PASTE) {
            if (paste == null) {
                return false;
            }
            String current = text == null ? "" : text.toString();
            int at = Math.max(0, Math.min(selectionEnd, current.length()));
            write(current.substring(0, at) + paste + current.substring(at), at + paste.length());
            return true;
        }
        return false;
    }

    private void write(String value, int cursor) {
        text = value;
        selectionStart = Math.max(0, Math.min(cursor, value.length()));
        selectionEnd = selectionStart;
        writes.add(value);
    }
}
