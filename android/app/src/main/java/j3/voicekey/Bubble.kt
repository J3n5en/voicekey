package j3.voicekey

import android.annotation.SuppressLint
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.PixelFormat
import android.os.SystemClock
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.WindowManager

/**
 * 悬浮球：点按说话（静音自动结束），长按说话松开结束，拖动换位置并记住
 *
 * 移动优先：按下后位移超过 touch slop 立刻转拖动并取消长按计时器，拖动期间和松手都不触发识别。
 */
@SuppressLint("ViewConstructor", "ClickableViewAccessibility")
class Bubble(private val svc: VoiceService) : View(svc) {
    private val wm = svc.getSystemService(WindowManager::class.java)
    private val dp = resources.displayMetrics.density
    private val size = (52 * dp).toInt()
    private val icon = svc.getDrawable(R.drawable.ic_wave)!!
    private val press = BubblePress(ViewConfiguration.get(context).scaledTouchSlop)
    private val longPressMs = ViewConfiguration.getLongPressTimeout().toLong()
    private val bg = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xE6171A2E.toInt() }
    private val ring = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3 * dp
        color = 0xFFFF3D8B.toInt()
    }
    private val lp = WindowManager.LayoutParams(
        size, size,
        WindowManager.LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
        WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        PixelFormat.TRANSLUCENT,
    ).apply { gravity = Gravity.TOP or Gravity.START }
    private var added = false
    private var downX = 0f
    private var downY = 0f
    private var downAt = 0L
    private var startX = 0
    private var startY = 0
    private val longPress: Runnable = Runnable {
        // 回调早于阈值到点时补齐再等，早到不算长按
        val wait = BubbleTouch.longPressWait(SystemClock.uptimeMillis(), downAt, longPressMs)
        if (wait > 0) {
            postDelayed(longPress, wait)
            return@Runnable
        }
        if (!press.hold()) return@Runnable
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
        svc.session.holdStart()
    }

    var level = 0f
        set(v) {
            field = v
            invalidate()
        }

    var active = false
        set(v) {
            if (field == v) return
            field = v
            if (!v) level = 0f
            invalidate()
        }

    fun show(on: Boolean) {
        if (on == added) return
        if (on) {
            place()
            wm.addView(this, lp)
        } else {
            removeCallbacks(longPress)
            press.up()
            wm.removeView(this)
        }
        added = on
    }

    private fun place() {
        val m = resources.displayMetrics
        val p = App.prefs
        lp.x = BubbleTouch.settleX(if (p.bubbleX != Prefs.UNSET) p.bubbleX else m.widthPixels - size - (8 * dp).toInt(), m.widthPixels, size)
        lp.y = BubbleTouch.settleY(if (p.bubbleY != Prefs.UNSET) p.bubbleY else (m.heightPixels * 0.4f).toInt(), m.heightPixels, size)
    }

    /** 旋转、折叠屏或分辨率变化后把球拉回新屏幕内：横向越界吸附到最近一侧，纵向位置保留 */
    fun reclamp() {
        if (added) settle()
    }

    /** 落位：钳进屏幕再记住，下次显示按记住的位置放 */
    private fun settle() {
        val m = resources.displayMetrics
        lp.x = BubbleTouch.settleX(lp.x, m.widthPixels, size)
        lp.y = BubbleTouch.settleY(lp.y, m.heightPixels, size)
        wm.updateViewLayout(this, lp)
        App.prefs.bubbleX = lp.x
        App.prefs.bubbleY = lp.y
    }

    override fun onDraw(c: Canvas) {
        val r = width / 2f
        c.drawCircle(r, r, r - 3 * dp, bg)
        if (active) {
            ring.alpha = (120 + 135 * level).toInt()
            c.drawCircle(r, r, r - 2 * dp, ring)
        }
        val pad = (14 * dp).toInt()
        icon.setBounds(pad, pad, width - pad, height - pad)
        icon.draw(c)
    }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                downX = e.rawX
                downY = e.rawY
                downAt = SystemClock.uptimeMillis()
                startX = lp.x
                startY = lp.y
                press.down()
                svc.session.prewarm()
                postDelayed(longPress, longPressMs)
            }
            MotionEvent.ACTION_MOVE -> {
                val dx = e.rawX - downX
                val dy = e.rawY - downY
                // 移动优先：越过 touch slop 就转拖动并丢掉长按，之后只挪浮窗
                if (press.move(dx, dy)) removeCallbacks(longPress)
                if (press.dragging) {
                    lp.x = startX + dx.toInt()
                    lp.y = startY + dy.toInt()
                    wm.updateViewLayout(this, lp)
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(longPress)
                when (press.up()) {
                    // 拖动松手只落位，绝不触发识别
                    BubblePress.Up.Drag -> settle()
                    BubblePress.Up.Hold -> svc.session.holdEnd()
                    BubblePress.Up.Tap -> if (e.actionMasked == MotionEvent.ACTION_UP) svc.session.tap()
                    BubblePress.Up.None -> {}
                }
            }
        }
        return true
    }
}
