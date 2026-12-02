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

/** 一次上屏的结果：走了哪条路（诊断用），以及文字有没有进输入框 */
class Outcome(val path: String, val landed: Boolean, val app: String? = null)

object Inject {
    /** 提交后等编辑器回报信号的窗口；超时又读不回正文，就按无法确认处理 */
    const val WINDOW_MS = 200L

    /**
     * 上屏顺序按“这条路这次能不能验证”排：正文可确认时先整体写回，它不经过输入连接，连接过期也照样落地；
     * 正文确认不了（占位文字、控件树被隐藏）才经输入连接提交，提交后先读回正文核对，
     * 读不回再等编辑器回报选区变化（Android 13+ 无障碍输入法会话）；都拿不到就复制并提示，绝不静默。
     * 结果经 done 回调给出，因为等信号是异步的。
     */
    fun insert(svc: VoiceService, node: AccessibilityNodeInfo?, text: String, done: (Outcome) -> Unit = {}) {
        // 焦点已经换了输入框就用新的那个：结果得落在用户眼前这个框里
        val target = svc.focusedInput() ?: node?.takeIf { it.refresh() }
        val typer = target?.let(::Typer)
        if (typer?.trusted == true && typer.update(text)) {
            return settle(svc, text, Outcome("settext:ok", true, target?.packageName?.toString()), done)
        }
        val owner = target?.packageName?.toString()
        val editor = svc.editor()
        // 连接落在别的应用上说明它已经过期，提交上去也进不了眼前这个输入框
        if (editor == null || (owner != null && editor.app != null && editor.app != owner)) {
            return rescue(svc, target, text, Outcome("commit:skip", false, owner), done)
        }
        val selections = svc.selections
        val finishes = svc.finishes
        editor.commit(text)
        val around = editor.surrounding(text.length + 1)
        when {
            around != null && landed(around, text) ->
                settle(svc, text, Outcome("commit:readback:ok", true, editor.app), done)
            around != null -> rescue(svc, target, text, Outcome("commit:readback:miss", false, editor.app), done)
            else -> svc.later(WINDOW_MS) {
                when {
                    svc.selections != selections ->
                        settle(svc, text, Outcome("commit:selection:ok", true, editor.app), done)
                    svc.finishes != finishes -> rescue(svc, target, text, Outcome("commit:finish", false, editor.app), done)
                    else -> rescue(svc, target, text, Outcome("commit:unknown", false, editor.app), done)
                }
            }
        }
    }

    private fun settle(svc: VoiceService, text: String, outcome: Outcome, done: (Outcome) -> Unit) {
        Diag.status(svc, outcome, text)
        done(outcome)
    }

    /**
     * 前面没能把文字写进输入框：粘贴能用就用，用不了才复制到剪贴板并给出提示。
     * 无法确认（unknown）时不粘贴，免得同一句话落两遍。
     */
    private fun rescue(svc: VoiceService, target: AccessibilityNodeInfo?, text: String, outcome: Outcome, done: (Outcome) -> Unit) {
        val doubt = outcome.path == "commit:unknown"
        if (!doubt && target != null && target.refresh() && target.performAction(AccessibilityNodeInfo.ACTION_PASTE)) {
            return settle(svc, text, Outcome("${outcome.path}:paste", true, outcome.app), done)
        }
        svc.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("VoiceKey", text))
        svc.hud.info(if (doubt) "没能确认是否已输入，已复制到剪贴板" else "已复制，长按输入框粘贴")
        settle(svc, text, Outcome("${outcome.path}:clipboard", false, outcome.app), done)
    }

    /** 光标前紧挨着这段文字，或可见范围里已经出现它（应用挪动了光标）都算进去了 */
    private fun landed(around: SurroundingText, text: String): Boolean {
        val body = around.text.toString()
        val cursor = maxOf(around.selectionStart, around.selectionEnd).coerceIn(0, body.length)
        if (cursor >= text.length && body.regionMatches(cursor - text.length, text, 0, text.length)) return true
        return body.contains(text)
    }
}
