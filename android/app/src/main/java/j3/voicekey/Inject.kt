package j3.voicekey

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE
import android.view.inputmethod.SurroundingText

/** 写入目标的最小面：提交一句话，并读回正文核对；真机实现见 VoiceService.editor() */
interface Editor {
    /** 连接落在哪个应用；拿不到为 null */
    val app: String?

    /** 在光标处提交；连接已过期时系统什么也不做，也不报错 */
    fun commit(text: String)

    /** 读回光标前后各 around 个字符；连接已失效或应用不支持时为 null */
    fun surrounding(around: Int): SurroundingText?
}

/** 在开始说话时的光标处替换成识别文本：每次以当时的原文为底整体写回 */
class Typer(private val node: AccessibilityNodeInfo) {
    /** null 表示拿不到可信正文：不整体写回，交给输入连接提交或粘贴 */
    private val base: String?
    private val start: Int
    private val end: Int

    /** 正文可确认时才允许整体写回；确认不了就只剩输入连接，否则会把占位文字当原文写回去 */
    val trusted get() = base != null

    init {
        node.refresh()
        val raw = node.text?.toString().orEmpty()
        // Telegram 等空输入框把占位文字当正文上报，且 isShowingHintText 为假、常不给 hintText，只能以输入连接里的真实正文为准
        val empty = VoiceService.instance?.editorEmpty()
        val hint = node.hintText?.toString()?.trim()
        val t = if (node.isShowingHintText || empty == true || (!hint.isNullOrEmpty() && raw.trim() == hint)) "" else raw
        var s = node.textSelectionStart
        var e = node.textSelectionEnd
        val valid = s in 0..t.length && e in 0..t.length
        if (!valid) {
            s = t.length
            e = t.length
        }
        // 选区无效又确认不了正文时，node.text 可能就是占位文字，不能拿来当底
        base = if (valid || empty == false || t.isEmpty()) t else null
        start = minOf(s, e)
        end = maxOf(s, e)
    }

    fun update(text: String): Boolean {
        val base = base ?: return false
        if (!node.refresh()) return false
        val full = base.substring(0, start) + text + base.substring(end)
        val ok = node.performAction(
            AccessibilityNodeInfo.ACTION_SET_TEXT,
            Bundle().apply { putCharSequence(ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE, full) },
        )
        if (ok) {
            val c = start + text.length
            node.performAction(
                AccessibilityNodeInfo.ACTION_SET_SELECTION,
                Bundle().apply {
                    putInt(ACTION_ARGUMENT_SELECTION_START_INT, c)
                    putInt(ACTION_ARGUMENT_SELECTION_END_INT, c)
                },
            )
        }
        return ok
    }
}

object Inject {
    /** 输入连接提交后的核对结果 */
    enum class Commit {
        /** 读回正文确认文字进去了 */
        Landed,

        /** 确认没进去，可以换别的路 */
        Missed,

        /** 读不回正文，无法确认 */
        Unknown,
    }

    /**
     * 上屏顺序按“这条路这次能不能验证”排：正文可确认时先整体写回，它不经过输入连接，连接过期也照样落地；
     * 正文确认不了（占位文字、控件树被隐藏）才经输入连接提交，并读回正文核对；两条路都没成功才动剪贴板。
     * 返回是否已写进输入框。
     */
    fun insert(svc: VoiceService, node: AccessibilityNodeInfo?, text: String): Boolean {
        // 焦点已经换了输入框就用新的那个：结果得落在用户眼前这个框里
        val target = svc.focusedInput() ?: node?.takeIf { it.refresh() }
        val typer = target?.let(::Typer)
        if (typer?.trusted == true && typer.update(text)) return true
        if (commit(svc, target?.packageName?.toString(), text) != Commit.Missed) return true
        svc.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("VoiceKey", text))
        if (target == null || !target.refresh() || !target.performAction(AccessibilityNodeInfo.ACTION_PASTE)) {
            svc.hud.info("已复制，长按输入框粘贴")
            return false
        }
        return true
    }

    /**
     * 经输入连接在光标处提交。commitText 没有返回值，连接过期时系统静默丢弃，只能提交后读回正文核对；
     * 读不回正文（应用不支持或连接已被收回）算无法确认，不能据此认定没进去，否则会写第二遍。
     */
    private fun commit(svc: VoiceService, app: String?, text: String): Commit {
        val editor = svc.editor() ?: return Commit.Missed
        // 连接落在别的应用上说明它已经过期，提交上去也进不了眼前这个输入框
        if (app != null && editor.app != null && editor.app != app) return Commit.Missed
        editor.commit(text)
        val around = editor.surrounding(text.length + 1) ?: return Commit.Unknown
        return if (landed(around, text)) Commit.Landed else Commit.Missed
    }

    /** 光标前紧挨着这段文字，或可见范围里已经出现它（应用挪动了光标）都算进去了 */
    private fun landed(around: SurroundingText, text: String): Boolean {
        val body = around.text.toString()
        val cursor = maxOf(around.selectionStart, around.selectionEnd).coerceIn(0, body.length)
        if (cursor >= text.length && body.regionMatches(cursor - text.length, text, 0, text.length)) return true
        return body.contains(text)
    }
}
