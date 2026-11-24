package be.dhaeyer.shiftalarm

/**
 * De brug naar het Rust-deel (libshiftalarm.so). Daar staat wanneer een wekker afgaat;
 * Kotlin vraagt het na, ook als de app zelf dicht is.
 */
object Native {
    init {
        System.loadLibrary("shiftalarm")
    }

    /**
     * De eerstvolgende wekker na [after] (seconden sinds 1970), als
     * "seconden\tid\tnaam\tRRGGBB\tbelduur\tgeluid", of "".
     */
    external fun nextRing(path: String, after: Long): String?

    /** De naam die in het venster met het toetsenbord getypt werd. */
    external fun nameEntered(name: String)

    /** Een geluidsbestand gekozen in de bestandskiezer: adres en bestandsnaam. */
    external fun soundPicked(uri: String, name: String)

    /** Wat de statusbalk en de navigatie innemen, in pixels. */
    external fun insetsChanged(top: Int, bottom: Int)

    /** De terugknop of het terugveeggebaar. */
    external fun back()
}
