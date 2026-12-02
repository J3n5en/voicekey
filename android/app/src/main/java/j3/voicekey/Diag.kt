package j3.voicekey

import android.os.Build
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * 上屏诊断：默认关闭。打开后每次上屏显示一行状态并记进设置页的日志，用户截图就能说明走了哪条路、
 * 编辑器有没有回报信号；关闭时只有一次布尔判断的开销。
 */
object Diag {
    const val KEEP = 30

    var on: Boolean
        get() = App.prefs.diag
        set(v) {
            App.prefs.diag = v
        }

    fun lines(): List<String> = App.prefs.diagLog

    fun clear() {
        App.prefs.diagLog = emptyList()
    }

    /** 记下一次上屏：走了哪条路、哪个应用、多长、两个信号累计到多少 */
    fun status(svc: VoiceService, outcome: Outcome, text: String) {
        if (!on) return
        val line = buildString {
            append(outcome.path)
            append(" app=").append(outcome.app ?: "-")
            append(" len=").append(text.length)
            append(" sel=").append(svc.selections)
            append(" fin=").append(svc.finishes)
            append(" sdk=").append(Build.VERSION.SDK_INT)
        }
        val stamp = SimpleDateFormat("HH:mm:ss", Locale.ROOT).format(Date())
        App.prefs.diagLog = (listOf("$stamp $line") + lines()).take(KEEP)
        svc.hud.diag(line)
    }
}
