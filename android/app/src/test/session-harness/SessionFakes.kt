@file:Suppress("UNUSED_PARAMETER")

package j3.voicekey

import android.view.accessibility.AccessibilityNodeInfo
import android.content.Context

enum class Channel(
    val id: String,
    val title: String,
    val short: String,
    val ready: Boolean = true,
    val needsLogin: Boolean = false,
    val loggedIn: Boolean = true,
) {
    A("a", "A", "A"), B("b", "B", "B"), C("c", "C", "C"), D("d", "D", "D"),
    E("e", "E", "E"), F("f", "F", "F"), G("g", "G", "G"), H("h", "H", "H"), I("i", "I", "I"),
    J("j", "J", "J", needsLogin = true, loggedIn = false)
    ;
    companion object {
        val online = entries.take(3)
        val Doubao = A
        fun of(id: String?) = entries.firstOrNull { it.id == id }
    }
}

object Keys {
    val DEFAULT = listOf(24)
    fun name(keys: List<Int>) = keys.joinToString("+")
}

object App { var prefs = Prefs(Context()) }

class Hud {
    val errors = mutableListOf<String>()
    val infos = mutableListOf<String>()
    fun error(text: String) { errors += text }
    fun info(text: String) { infos += text }
}

class VoiceService {
    val hud = Hud()
    val inserted = mutableListOf<String>()
    var insertOk = true
    var sends = 0
    var changes = 0
    fun focusedInput() = AccessibilityNodeInfo()
    fun onSessionChanged() { changes++ }
    fun onLevel(value: Float) {}
    fun send(node: AccessibilityNodeInfo?) { sends++ }
}

class Recorder(onPcm: (FloatArray, Int) -> Unit, onLevel: (Float) -> Unit, onSilenced: () -> Unit) {
    fun stop() {}
    companion object { const val RATE = 16_000 }
}

object MicService { fun start(svc: VoiceService) {} }
class Typer(node: AccessibilityNodeInfo) {
    fun update(text: String): Boolean {
        updates += text
        return false
    }

    companion object {
        /** 实时写入过的文字，用来验证流式上屏拿到的是处理后的文本 */
        val updates = mutableListOf<String>()
    }
}
object Inject {
    fun insert(svc: VoiceService, node: AccessibilityNodeInfo?, text: String): Boolean {
        svc.inserted += text
        return svc.insertOk
    }
}

/**
 * 保留释放后的监听器，以验证 free 不取消识别、晚到事件由真实 Session 的状态与代际校验丢弃。
 *
 * Listeners survive handle release: free does not cancel recognition, so the real Session
 * must reject late events using its terminal-state and generation checks.
 */
object Native {
    const val PARTIAL = 0
    const val FINAL = 1
    const val ERROR = 2
    const val RECONNECT = 3
    val listeners = mutableMapOf<Long, (Int, String) -> Unit>()
    val freed = mutableListOf<Long>()
    val finished = mutableListOf<Long>()
    data class JevRequest(val config: String, val texts: List<String>, val callback: (Int, String) -> Unit)
    val jev = mutableListOf<JevRequest>()
    var jevError: String? = "disabled"
    private var nextHandle = 1L

    fun reset() {
        listeners.clear()
        freed.clear()
        finished.clear()
        jev.clear()
        jevError = "disabled"
        stripCalls = 0
        trailingCalls = 0
        nextHandle = 1L
    }

    fun start(id: String, rate: Int, listener: (Int, String) -> Unit): Long {
        val handle = nextHandle++
        listeners[handle] = listener
        return handle
    }
    fun push(handle: Long, pcm: FloatArray, n: Int) {}
    fun finish(handle: Long) { finished += handle }
    fun free(handle: Long) { freed += handle }
    fun prewarm(id: String) {}
    fun jevCheck(config: String) = jevError
    fun jevPick(config: String, texts: Array<String>, listener: (Int, String) -> Unit) {
        jev += JevRequest(config, texts.toList(), listener)
    }

    /**
     * 接线替身：只去掉中文句读（ASCII 数字、时间、网址保持原样），用来验证开关是否真的走到上屏路径。
     * 真实剥离规则在 crates/core/src/util.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-in: strip Chinese sentence marks only, so tests prove the setting reaches the
     * insertion paths. The real rule lives in crates/core/src/util.rs and is covered by Rust tests.
     */
    var stripCalls = 0
    fun stripPunctuation(text: String): String {
        stripCalls++
        return text.filterNot { it in "，。！？；：、" }
    }

    /**
     * 接线替身：只去掉结尾的中文句号、叹号、问号，用来验证「只去句尾」档是否真的走到上屏路径。
     * 真实规则在 crates/core/src/util.rs，由 Rust 单测覆盖。
     *
     * Wiring stand-in: trim trailing Chinese sentence marks only, so tests prove the trailing mode
     * reaches the insertion paths. The real rule lives in crates/core/src/util.rs and is covered by Rust tests.
     */
    var trailingCalls = 0
    fun stripTrailingPunctuation(text: String): String {
        trailingCalls++
        return text.trimEnd().trimEnd('。', '！', '？')
    }
}
