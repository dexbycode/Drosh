package dev.drosh.domain.input.keyrow

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/**
 * The modifier key row's catalog, as Rust produces it.
 *
 * [keys] is the palette — every key the row can show — and [groups] is the
 * arrangement in use, as key ids. The two are separate because a stored layout
 * replaces only the arrangement: an editor's palette is the keys the layout does
 * not already place.
 */
@Serializable
data class KeyRowCatalog(
    val schema: Int,
    val keys: List<KeySpec>,
    val groups: List<List<Int>>,
    val repeat: RepeatSpec = RepeatSpec(),
) {

    /** The key with [id], or null when the catalog does not hold it. */
    fun key(id: Int): KeySpec? = keys.firstOrNull { it.id == id }

    /** The keys of one group, in order, skipping any id the palette lacks. */
    fun keysOf(group: List<Int>): List<KeySpec> = group.mapNotNull(::key)

    /**
     * The arrangement as slugs, which is what is persisted.
     *
     * Ids are an implementation detail of one catalog build; a settings file
     * that froze them would break on a renumber.
     */
    fun canonicalGroups(): List<List<String>> =
        groups.map { group -> group.mapNotNull { key(it)?.slug } }

    /**
     * The same catalog with a new arrangement, given as slugs.
     *
     * The editor's preview needs this: it holds the layout as slugs (the shape
     * that persists) while the row draws ids. A slug the palette lacks is
     * dropped, which is the same rule Rust applies.
     */
    fun withGroups(slugGroups: List<List<String>>): KeyRowCatalog =
        copy(groups = slugGroups.map { group -> group.mapNotNull { slug -> keys.firstOrNull { it.slug == slug }?.id } })

    companion object {
        /** The only schema this app understands. */
        const val SCHEMA: Int = 1

        /** The catalog before Rust has answered; renders no keys. */
        val EMPTY: KeyRowCatalog = KeyRowCatalog(SCHEMA, emptyList(), emptyList(), RepeatSpec())

        private val json = Json { ignoreUnknownKeys = true }

        /**
         * Parse Rust's catalog JSON. An unknown schema is refused whole: a row
         * half-understood is worse than no row.
         */
        fun fromJson(text: String): KeyRowCatalog? {
            if (text.isBlank()) return null
            val catalog = runCatching { json.decodeFromString<KeyRowCatalog>(text) }.getOrNull()
                ?: return null
            return if (catalog.schema == SCHEMA) catalog else null
        }
    }
}

/** One key: its stable id, its stable slug, and how it behaves and paints. */
@Serializable
data class KeySpec(
    val id: Int,
    val slug: String,
    val label: String,
    val kind: KeyKind,
    val style: KeyStyle = KeyStyle.Default,
    val repeatable: Boolean = false,
    /** The character a [KeyKind.Text] key types; null for every other kind. */
    val text: String? = null,
)

/** What a key does. */
@Serializable
enum class KeyKind {
    @SerialName("modifier")
    Modifier,

    @SerialName("text")
    Text,

    @SerialName("nav")
    Nav,

    @SerialName("function")
    Function,
}

/** How a key is painted; the colours come from the theme, not from here. */
@Serializable
enum class KeyStyle {
    @SerialName("default")
    Default,

    @SerialName("modifier")
    Modifier,

    @SerialName("function")
    Function,
}

/** Key-repeat timing, in milliseconds, from the catalog. */
@Serializable
data class RepeatSpec(
    @SerialName("initial_delay_ms") val initialDelayMs: Long = 400,
    @SerialName("period_ms") val periodMs: Long = 60,
)

/** The wire form of a layout request: the arrangement as slugs. */
@Serializable
data class KeyRowLayoutRequest(
    val schema: Int = KeyRowCatalog.SCHEMA,
    val groups: List<List<String>>,
)