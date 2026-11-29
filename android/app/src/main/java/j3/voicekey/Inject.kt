package j3.voicekey

import android.content.ClipData
import android.content.ClipboardManager
import android.os.Bundle
import android.view.accessibility.AccessibilityNodeInfo
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT
import android.view.accessibility.AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE

/** 在开始说话时的光标处替换成识别文本：每次以当时的原文为底整体写回 */
class Typer(private val node: AccessibilityNodeInfo) {
    /** null 表示拿不到可信正文：不整体写回，交给输入连接提交或粘贴 */
    private val base: String?
    private val start: Int
    private val end: Int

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
    /** 先经输入连接在光标处提交，不行再整体写回，再不行走剪贴板粘贴，仍失败则只复制；返回是否已写进输入框 */
    fun insert(svc: VoiceService, node: AccessibilityNodeInfo?, text: String): Boolean {
        if (svc.commit(text)) return true
        if (node != null && Typer(node).update(text)) return true
        svc.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("VoiceKey", text))
        if (node == null || !node.refresh() || !node.performAction(AccessibilityNodeInfo.ACTION_PASTE)) {
            svc.hud.info("已复制，长按输入框粘贴")
            return false
        }
        return true
    }
}
