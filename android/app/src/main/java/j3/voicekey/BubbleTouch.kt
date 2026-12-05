package j3.voicekey

import kotlin.math.hypot

/** 悬浮球的触摸判据与落位计算。不依赖 Android framework，可在 JVM 上直接验证 */
object BubbleTouch {
    /** 累计位移是否已超过 touch slop。超过即按拖动处理，长按计时器同时作废 */
    fun beyondSlop(dx: Float, dy: Float, slop: Int): Boolean = hypot(dx, dy) > slop

    /** 长按还差多久到阈值，0 表示已到点。主线程繁忙时回调可能早到或晚到，据此校正 */
    fun longPressWait(now: Long, downAt: Long, timeout: Long): Long = (downAt + timeout - now).coerceAtLeast(0)

    /** 落位横坐标：屏内位置原样保留，越界吸附到最近一侧 */
    fun settleX(x: Int, screenW: Int, width: Int): Int = x.coerceIn(0, maxOf(screenW - width, 0))

    /** 落位纵坐标：始终钳在屏内，保留纵向位置 */
    fun settleY(y: Int, screenH: Int, height: Int): Int = y.coerceIn(0, maxOf(screenH - height, 0))
}

/**
 * 一次按压的状态机：移动优先。
 *
 * 按下后位移超过 touch slop 即转入拖动，长按计时器一并作废，松手只落位不识别；
 * 长按已经触发后不再转拖动，否则松开说话时手指的抖动会中途截断录音。
 */
class BubblePress(private val slop: Int) {
    enum class Up { None, Drag, Hold, Tap }

    /** 手指是否还按着，晚到的长按回调据此丢弃 */
    var pressed = false
        private set
    var dragging = false
        private set
    var held = false
        private set

    fun down() {
        pressed = true
        dragging = false
        held = false
    }

    /** 推进位移，返回 true 表示这一下转入拖动，调用方应取消长按计时器 */
    fun move(dx: Float, dy: Float): Boolean {
        if (!pressed || dragging || held || !BubbleTouch.beyondSlop(dx, dy, slop)) return false
        dragging = true
        return true
    }

    /** 长按计时器到点，返回 true 表示开始长按识别 */
    fun hold(): Boolean {
        if (!pressed || dragging || held) return false
        held = true
        return true
    }

    /** 松手：拖动只落位，长按结束识别，其余是点按 */
    fun up(): Up {
        if (!pressed) return Up.None
        pressed = false
        val out = when {
            dragging -> Up.Drag
            held -> Up.Hold
            else -> Up.Tap
        }
        dragging = false
        held = false
        return out
    }
}
