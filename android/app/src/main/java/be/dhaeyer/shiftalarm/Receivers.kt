package be.dhaeyer.shiftalarm

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Android meldt dat het tijd is: begin te bellen. */
class AlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val ring = Ring.from(intent) ?: return
        context.startForegroundService(ring.into(Intent(context, RingService::class.java)))
    }
}

/** Na een herstart, een update of een andere klok/tijdzone: de wekker opnieuw zetten. */
class BootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        Alarms.schedule(context)
    }
}
