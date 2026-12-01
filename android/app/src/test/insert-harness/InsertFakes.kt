@file:Suppress("UNUSED_PARAMETER")

package j3.voicekey

import android.content.ClipboardManager
import android.view.accessibility.AccessibilityNodeInfo

class Hud {
    val errors = mutableListOf<String>()
    val infos = mutableListOf<String>()

    fun error(text: String) {
        errors += text
    }

    fun info(text: String) {
        infos += text
    }
}

/**
 * 假输入连接。stale 表示系统已把 IME 焦点收走：提交被静默丢弃，调用方拿不到失败信号。
 *
 * Fake input connection. stale models IME focus already taken away: the commit is dropped
 * silently and the caller gets no failure signal.
 */
class Link(val app: String?, var body: String = "", var cursor: Int = 0, var stale: Boolean = false) {
    var commits = 0
        private set

    fun commit(text: String) {
        commits++
        if (stale) return
        body = body.substring(0, cursor) + text + body.substring(cursor)
        cursor += text.length
    }
}

class VoiceService {
    val hud = Hud()
    var focus: AccessibilityNodeInfo? = null
    var link: Link? = null
    /** 输入连接里的正文是否为空；null 表示拿不到 */
    var empty: Boolean? = null
    private val clipboard = ClipboardManager()

    fun focusedInput() = focus

    fun editorEmpty() = empty

    /** 只要有连接对象就返回“成功”，系统静默丢弃时也一样 */
    fun commit(text: String): Boolean {
        val l = link ?: return false
        l.commit(text)
        return true
    }

    @Suppress("UNCHECKED_CAST")
    fun <T> getSystemService(cls: Class<T>): T = when (cls) {
        ClipboardManager::class.java -> clipboard as T
        else -> error("unsupported service $cls")
    }

    companion object {
        var instance: VoiceService? = null
    }
}
