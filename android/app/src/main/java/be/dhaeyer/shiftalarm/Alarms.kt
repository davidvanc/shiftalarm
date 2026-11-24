package be.dhaeyer.shiftalarm

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import java.io.File

/**
 * Eén keer bellen: wanneer (seconden sinds 1970), welke wekker, zijn naam en kleur,
 * hoelang hij belt (seconden) en met welk geluid (leeg: het wekkergeluid van de gsm).
 */
data class Ring(
    val at: Long,
    val id: Long,
    val name: String,
    val color: Int,
    val seconds: Int = 60,
    val sound: String = "",
    val snoozed: Boolean = false,
) {
    fun into(intent: Intent): Intent = intent
        .putExtra("at", at)
        .putExtra("id", id)
        .putExtra("name", name)
        .putExtra("color", color)
        .putExtra("seconds", seconds)
        .putExtra("sound", sound)
        .putExtra("snoozed", snoozed)

    companion object {
        fun from(intent: Intent?): Ring? {
            if (intent == null || !intent.hasExtra("at")) return null
            return Ring(
                at = intent.getLongExtra("at", 0),
                id = intent.getLongExtra("id", 0),
                name = intent.getStringExtra("name") ?: "Shiftalarm",
                color = intent.getIntExtra("color", 0xFFFFB347.toInt()),
                seconds = intent.getIntExtra("seconds", 60),
                sound = intent.getStringExtra("sound") ?: "",
                snoozed = intent.getBooleanExtra("snoozed", false),
            )
        }
    }
}

/**
 * Zet de wekker bij Android. Er staat er altijd hoogstens één: de eerstvolgende. Na
 * elke wijziging in de app, na het bellen en na een herstart wordt hij opnieuw gezet.
 */
object Alarms {
    private const val NEXT = 1
    private const val SNOOZE = 2
    const val SNOOZE_MINUTES = 5

    fun file(context: Context) = File(context.filesDir, "wekkers.json")

    /** De eerstvolgende wekker na [after], uitgerekend door het Rust-deel. */
    fun next(context: Context, after: Long): Ring? {
        val line = runCatching { Native.nextRing(file(context).path, after) }.getOrNull() ?: return null
        val parts = line.split('\t')
        if (parts.size < 4) return null
        return runCatching {
            Ring(
                at = parts[0].toLong(),
                id = parts[1].toLong(),
                name = parts[2],
                color = 0xFF000000.toInt() or parts[3].toInt(16),
                seconds = parts.getOrNull(4)?.toIntOrNull() ?: 60,
                sound = parts.getOrNull(5) ?: "",
            )
        }.getOrNull()
    }

    /** Zet de eerstvolgende wekker na [after], of haalt hem weg als er geen meer is. */
    fun schedule(context: Context, after: Long = System.currentTimeMillis() / 1000) {
        val ring = next(context, after)
        if (ring == null) {
            manager(context).cancel(pending(context, NEXT, null))
        } else {
            set(context, NEXT, ring)
        }
    }

    fun snooze(context: Context, ring: Ring) {
        val at = System.currentTimeMillis() / 1000 + SNOOZE_MINUTES * 60
        set(context, SNOOZE, ring.copy(at = at, snoozed = true))
    }

    private fun set(context: Context, code: Int, ring: Ring) {
        val manager = manager(context)
        val show = PendingIntent.getActivity(
            context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val operation = pending(context, code, ring)
        try {
            // Als wekker gezet: Android toont het klokje bovenaan en laat hem op de seconde afgaan.
            manager.setAlarmClock(AlarmManager.AlarmClockInfo(ring.at * 1000, show), operation)
        } catch (e: SecurityException) {
            // Geen toestemming voor exacte wekkers: dan zo precies als Android toelaat.
            manager.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, ring.at * 1000, operation)
        }
    }

    private fun pending(context: Context, code: Int, ring: Ring?): PendingIntent {
        val intent = Intent(context, AlarmReceiver::class.java)
        ring?.into(intent)
        return PendingIntent.getBroadcast(
            context, code, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    private fun manager(context: Context) = context.getSystemService(AlarmManager::class.java)
}
