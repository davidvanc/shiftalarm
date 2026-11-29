package be.dhaeyer.shiftalarm

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.provider.Settings
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Belt: het gekozen geluid (of dat van de wekker van de gsm), trillen, en een melding die
 * groot over het vergrendelscherm komt. Blijft bezig tot Stop of Sluimer, of tot de
 * belduur van de wekker om is (5 tot 60 seconden).
 */
class RingService : Service() {
    private val handler = Handler(Looper.getMainLooper())
    private var player: MediaPlayer? = null
    private var vibrator: Vibrator? = null
    private var ring: Ring? = null
    private var started = 0L

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            STOP -> {
                finish()
                return START_NOT_STICKY
            }
            SNOOZE -> {
                ring?.let { Alarms.snooze(this, it) }
                finish()
                return START_NOT_STICKY
            }
        }
        val next = Ring.from(intent)
        if (next == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        val already = ring != null
        ring = next
        foreground(next)
        if (!already) {
            started = SystemClock.elapsedRealtime()
            // Aanzwellen in een derde van de belduur, hoogstens een halve minuut.
            swell = (next.seconds / 3f).coerceIn(1f, 30f)
            startSound(next.sound)
            startVibration()
            handler.post(louder)
            handler.postDelayed({ finish() }, next.seconds.coerceIn(5, 60) * 1000L)
        }
        // De volgende wekker meteen klaarzetten, ook als niemand op Stop tikt.
        Alarms.schedule(this, if (next.snoozed) System.currentTimeMillis() / 1000 else next.at)
        // Staat de app vooraan, dan meteen het belscherm; anders doet de melding dat.
        runCatching { startActivity(ringScreen(next).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
        return START_NOT_STICKY
    }

    private fun ringScreen(ring: Ring) = ring.into(Intent(this, RingActivity::class.java))

    /** Stop en Sluimer in de melding mogen zonder de gsm te ontgrendelen. */
    private fun unlocked(builder: Notification.Action.Builder): Notification.Action {
        if (Build.VERSION.SDK_INT >= 31) builder.setAuthenticationRequired(false)
        return builder.build()
    }

    private fun action(name: String) = PendingIntent.getService(
        this, name.hashCode(), Intent(this, RingService::class.java).setAction(name), PendingIntent.FLAG_IMMUTABLE,
    )

    /**
     * De melding van de wekker. Het "volledig scherm" erin opent het belscherm boven het
     * vergrendelscherm; Android doet dat telkens de melding nieuw geplaatst wordt.
     */
    private fun alert(ring: Ring): Notification {
        val manager = getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(CHANNEL, getString(R.string.channel_name), NotificationManager.IMPORTANCE_HIGH).apply {
            description = getString(R.string.channel_description)
            setSound(null, null)
            enableVibration(false)
            lockscreenVisibility = Notification.VISIBILITY_PUBLIC
        }
        manager.createNotificationChannel(channel)

        val open = PendingIntent.getActivity(
            this, 0, ringScreen(ring), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val icon = Icon.createWithResource(this, R.drawable.ic_wekker)
        val time = SimpleDateFormat("HH:mm", Locale.ROOT).format(Date(ring.at * 1000))
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_wekker)
            .setContentTitle(ring.name)
            .setContentText(time)
            .setColor(ring.color)
            .setCategory(Notification.CATEGORY_ALARM)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOngoing(true)
            .setContentIntent(open)
            .setFullScreenIntent(open, true)
            .addAction(unlocked(Notification.Action.Builder(icon, getString(R.string.snooze, Alarms.SNOOZE_MINUTES), action(SNOOZE))))
            .addAction(unlocked(Notification.Action.Builder(icon, getString(R.string.stop), action(STOP))))
            .build()
    }

    /**
     * Het belscherm is weg (thuisknop, weggeveegd) terwijl de wekker nog belt. Op een
     * vergrendelde gsm zou je dan moeten ontgrendelen om hem stil te krijgen, want het
     * vergrendelscherm toont de melding niet altijd. Een nieuwe melding met "volledig
     * scherm" laat Android het belscherm meteen terugzetten.
     */
    fun reshow() {
        val ring = ring ?: return
        val manager = getSystemService(NotificationManager::class.java)
        manager.cancel(AGAIN)
        manager.notify(AGAIN, alert(ring))
    }

    private fun foreground(ring: Ring) {
        val notification = alert(ring)
        if (Build.VERSION.SDK_INT >= 34) {
            try {
                startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED)
            } catch (e: Exception) {
                startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            }
        } else {
            startForeground(ID, notification)
        }
    }

    /** Het eigen geluid; lukt dat niet (bestand weg), dan dat van de wekker van de gsm. */
    private fun startSound(own: String) {
        val attributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_ALARM)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        val choices = listOfNotNull(
            own.takeIf { it.isNotEmpty() }?.let { Uri.parse(it) },
            RingtoneManager.getActualDefaultRingtoneUri(this, RingtoneManager.TYPE_ALARM),
            Settings.System.DEFAULT_ALARM_ALERT_URI,
            RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),
        )
        player = choices.firstNotNullOfOrNull { uri: Uri ->
            runCatching {
                MediaPlayer().apply {
                    setAudioAttributes(attributes)
                    setDataSource(this@RingService, uri)
                    isLooping = true
                    setVolume(START_VOLUME, START_VOLUME)
                    prepare()
                    start()
                }
            }.getOrNull()
        }
    }

    private var swell = 30f

    /** Zacht beginnen en aanzwellen tot vol volume. */
    private val louder = object : Runnable {
        override fun run() {
            val seconds = (SystemClock.elapsedRealtime() - started) / 1000f
            val volume = (START_VOLUME + (1f - START_VOLUME) * seconds / swell).coerceAtMost(1f)
            player?.setVolume(volume, volume)
            if (volume < 1f) handler.postDelayed(this, 250)
        }
    }

    private fun startVibration() {
        val vibrator = if (Build.VERSION.SDK_INT >= 31) {
            getSystemService(VibratorManager::class.java).defaultVibrator
        } else {
            getSystemService(Vibrator::class.java)
        }
        this.vibrator = vibrator
        val pattern = VibrationEffect.createWaveform(longArrayOf(0, 700, 500), 0)
        val attributes = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).build()
        @Suppress("DEPRECATION")
        vibrator?.vibrate(pattern, attributes)
    }

    override fun onCreate() {
        super.onCreate()
        running = this
    }

    private fun finish() {
        getSystemService(NotificationManager::class.java).cancel(AGAIN)
        handler.removeCallbacksAndMessages(null)
        player?.let { runCatching { it.stop() }; it.release() }
        player = null
        vibrator?.cancel()
        vibrator = null
        ring = null
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
        stopped?.invoke()
    }

    override fun onDestroy() {
        if (running === this) running = null
        getSystemService(NotificationManager::class.java).cancel(AGAIN)
        handler.removeCallbacksAndMessages(null)
        player?.release()
        vibrator?.cancel()
        super.onDestroy()
    }

    companion object {
        const val STOP = "be.dhaeyer.shiftalarm.STOP"
        const val SNOOZE = "be.dhaeyer.shiftalarm.SNOOZE"
        private const val CHANNEL = "wekker"
        private const val ID = 1
        /** De tweede melding, om het belscherm terug te halen. */
        private const val AGAIN = 2
        private const val START_VOLUME = 0.3f

        /** Het belscherm sluit zichzelf als het bellen ophoudt. */
        var stopped: (() -> Unit)? = null

        /** De dienst die nu draait (zelfde proces als het belscherm). */
        var running: RingService? = null
            private set

        /** Belt hij nog? */
        val ringing: Boolean get() = running?.ring != null
    }
}
