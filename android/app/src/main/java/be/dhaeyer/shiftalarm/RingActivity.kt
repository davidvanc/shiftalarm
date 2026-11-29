package be.dhaeyer.shiftalarm

import android.app.Activity
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.view.Gravity
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.window.OnBackInvokedDispatcher
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Het scherm als de wekker afgaat: in de kleur van de wekker, met Sluimer en Stop. */
class RingActivity : Activity() {
    private val dp get() = resources.displayMetrics.density

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (Build.VERSION.SDK_INT >= 27) {
            setShowWhenLocked(true)
            setTurnScreenOn(true)
        } else {
            @Suppress("DEPRECATION")
            window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        // Het scherm voluit, zolang dit scherm openstaat.
        window.attributes = window.attributes.apply {
            screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL
        }
        val ring = Ring.from(intent)
        if (ring == null) {
            finish()
            return
        }
        setContentView(layout(ring))
        RingService.stopped = { runOnUiThread { finish() } }
        if (Build.VERSION.SDK_INT >= 33) {
            // Terug doet niets: eerst kiezen, stop of sluimer.
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT) {}
        }
    }

    @Deprecated("Enkel voor Android 12 en ouder")
    override fun onBackPressed() {
        // Terug doet niets: eerst kiezen, stop of sluimer.
    }

    override fun onDestroy() {
        RingService.stopped = null
        super.onDestroy()
    }

    /** Stop of Sluimer gekozen: dan mag dit scherm weg. */
    private var chosen = false

    private fun send(action: String) {
        chosen = true
        startService(Intent(this, RingService::class.java).setAction(action))
        finish()
    }

    override fun onStop() {
        super.onStop()
        // Weg door de thuisknop of door weg te vegen, terwijl hij nog belt: meteen terug.
        // Ging enkel het scherm uit (aan/uit-knop), dan niet: bij het aanzetten staat dit
        // scherm er nog.
        val screenOn = getSystemService(PowerManager::class.java).isInteractive
        if (!chosen && !isFinishing && screenOn && RingService.ringing) {
            RingService.running?.reshow()
        }
    }

    private fun layout(ring: Ring): View {
        val background = blend(ring.color, Color.BLACK, 0.55f)
        val locale = Locale.forLanguageTag(getString(R.string.locale))
        // De buitenste laag houdt vrij wat statusbalk en navigatie innemen (en verandert
        // daarvoor zijn eigen marge); de binnenste krijgt de marge rond de inhoud.
        val outer = FrameLayout(this).apply {
            setBackgroundColor(background)
            fitsSystemWindows = true
        }
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            val side = (28 * dp).toInt()
            setPadding(side, (72 * dp).toInt(), side, (28 * dp).toInt())
        }
        outer.addView(root, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT))
        root.addView(label(SimpleDateFormat("HH:mm", locale).format(Date()), 88f, Color.WHITE, bold = true))
        root.addView(label(ring.name, 30f, Color.WHITE, bold = true))
        root.addView(label(SimpleDateFormat("EEEE d MMMM", locale).format(Date()), 17f, blend(Color.WHITE, ring.color, 0.3f), bold = false))
        root.addView(View(this), LinearLayout.LayoutParams(0, 0, 1f))
        root.addView(
            button(getString(R.string.snooze, Alarms.SNOOZE_MINUTES), 22f, blend(ring.color, Color.BLACK, 0.3f), Color.WHITE) { send(RingService.SNOOZE) },
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, (70 * dp).toInt()).apply { bottomMargin = (20 * dp).toInt() },
        )
        root.addView(
            button(getString(R.string.stop), 32f, ring.color, inkOn(ring.color)) { send(RingService.STOP) },
            LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, (96 * dp).toInt()),
        )
        return outer
    }

    private fun label(text: String, size: Float, color: Int, bold: Boolean) = TextView(this).apply {
        this.text = text
        textSize = size
        setTextColor(color)
        gravity = Gravity.CENTER
        if (bold) typeface = Typeface.DEFAULT_BOLD
    }

    private fun button(text: String, size: Float, fill: Int, ink: Int, onClick: () -> Unit) = Button(this).apply {
        this.text = text
        textSize = size
        isAllCaps = false
        typeface = Typeface.DEFAULT_BOLD
        setTextColor(ink)
        background = GradientDrawable().apply {
            setColor(fill)
            cornerRadius = 14 * dp
        }
        setOnClickListener { onClick() }
    }

    private fun blend(a: Int, b: Int, t: Float): Int {
        fun mix(x: Int, y: Int) = (x + (y - x) * t).toInt()
        return Color.rgb(
            mix(Color.red(a), Color.red(b)),
            mix(Color.green(a), Color.green(b)),
            mix(Color.blue(a), Color.blue(b)),
        )
    }

    /** Zwart of wit, wat het best leesbaar is op deze kleur (zoals in het Rust-deel). */
    private fun inkOn(color: Int): Int {
        val light = 0.299 * Color.red(color) + 0.587 * Color.green(color) + 0.114 * Color.blue(color)
        return if (light > 160) Color.rgb(24, 24, 28) else Color.WHITE
    }
}
