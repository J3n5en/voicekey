package android.os;

import java.util.HashMap;
import java.util.Map;

/** 假 Bundle：只保存上屏用到的字符与整数参数 */
public class Bundle {
    private final Map<String, Object> values = new HashMap<>();

    public Bundle putCharSequence(String name, CharSequence value) {
        values.put(name, value);
        return this;
    }

    public Bundle putInt(String name, int value) {
        values.put(name, value);
        return this;
    }

    public CharSequence getCharSequence(String name) {
        return (CharSequence) values.get(name);
    }

    public int getInt(String name) {
        Object v = values.get(name);
        return v instanceof Integer ? (Integer) v : 0;
    }
}
