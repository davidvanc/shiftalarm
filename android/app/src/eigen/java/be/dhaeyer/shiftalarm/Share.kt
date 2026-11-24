package be.dhaeyer.shiftalarm

import android.app.Activity
import android.content.Intent
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File

/**
 * Deel deze app (alleen in de eigen versie): kopieert het geïnstalleerde
 * installatiebestand naar de cache en biedt het aan via de gewone deelkiezer (Quick
 * Share, WhatsApp, bluetooth). Wat je deelt is altijd precies de versie die jij draait.
 * Zelfde aanpak als NetClean en Tolk.
 */
object Share {
    const val ENABLED = true

    fun app(activity: Activity) {
        val installed = File(activity.applicationInfo.sourceDir)
        val folder = File(activity.cacheDir, "export").apply { mkdirs() }
        val copy = File(folder, "Shiftalarm.apk")
        if (runCatching { installed.copyTo(copy, overwrite = true) }.isFailure) {
            Toast.makeText(activity, activity.getString(R.string.share_failed), Toast.LENGTH_SHORT).show()
            return
        }
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.files", copy)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "application/vnd.android.package-archive"
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, "Shiftalarm")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        activity.startActivity(Intent.createChooser(intent, activity.getString(R.string.share_title)))
    }
}
