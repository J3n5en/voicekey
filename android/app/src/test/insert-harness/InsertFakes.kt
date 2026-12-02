@file:Suppress("UNUSED_PARAMETER")

package j3.voicekey

import android.content.ClipboardManager
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.SurroundingText

class Hud {
    val errors = mutableListOf<String>()
    val infos = mutableListOf<String>()
    val diags = mutableListOf<String>()

    fun error(text: String) {
        errors += text
    }

    fun info(text: String) {
        infos += text
    }

    fun diag(text: String) {
        diags += text
    }
}

/** 假诊断：只记走过的路径，真机实现见 Diag.kt */
object Diag {
    val lines = mutableListOf<String>()
    var on = false

    fun status(svc: VoiceService, outcome: Outcome, text: String) {
        if (!on) return
        lines += outcome.path
        svc.hud.diag(outcome.path)
    }

    fun clear() {
        lines.clear()
    }
}

/**
 * 假输入连接。stale 表示系统已把 IME 焦点收走：提交被静默丢弃，调用方拿不到失败信号；
 * readable = false 表示应用不实现读回正文（微信一类）。
 *
 * Fake input connection. stale models IME focus already taken away: the commit is dropped
 * silently and the caller gets no failure signal. readable = false models an app that does
 * not implement surrounding-text read-back.
 */
class Link(
    override val app: String?,
    var body: String = "",
    var cursor: Int = 0,
    var stale: Boolean = false,
    var readable: Boolean = true,
    /** 应用悄悄丢掉这次提交（例如只读输入框）；读回正文能看出没进去 */
    var acceptsCommit: Boolean = true,
) : Editor {
    var commits = 0
        private set

    override fun commit(text: String) {
        commits++
        if (stale || !acceptsCommit) return
        body = body.substring(0, cursor) + text + body.substring(cursor)
        cursor += text.length
    }

    override fun surrounding(around: Int): SurroundingText? {
        if (!readable || stale) return null
        val from = (cursor - around).coerceAtLeast(0)
        val to = (cursor + around).coerceAtMost(body.length)
        return SurroundingText(body.substring(from, to), cursor - from, cursor - from)
    }
}

class VoiceService {
    val hud = Hud()
    var focus: AccessibilityNodeInfo? = null
    var link: Link? = null
    /** 输入连接里的正文是否为空；null 表示拿不到 */
    var empty: Boolean? = null

    /** 编辑器回报的信号：选区变化、输入结束 */
    var selections = 0
    var finishes = 0

    private val clipboard = ClipboardManager()
    private val queue = mutableListOf<() -> Unit>()

    fun focusedInput() = focus

    fun editorEmpty() = empty

    fun editor() = link

    /** 判定窗口：由测试用 advance() 推进，时间不出现在断言里 */
    fun later(ms: Long, block: () -> Unit) {
        queue += block
    }

    fun pending() = queue.size

    fun advance() {
        val due = queue.toList()
        queue.clear()
        due.forEach { it() }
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
