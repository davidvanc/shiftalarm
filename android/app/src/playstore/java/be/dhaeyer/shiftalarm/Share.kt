package be.dhaeyer.shiftalarm

import android.app.Activity

/**
 * De Play Store-versie geeft geen installatiebestanden door: wie de app wil, haalt hem
 * uit de Play Store. De knop verschijnt dan ook niet (ENABLED = false).
 */
object Share {
    const val ENABLED = false

    @Suppress("UNUSED_PARAMETER")
    fun app(activity: Activity) {}
}
