package space.wavedot.core.domain.library

private val WHITESPACE = Regex("\\s+")

internal fun normalize(value: String, maxLength: Int): String? =
    value.trim().replace(WHITESPACE, " ").take(maxLength).ifEmpty { null }
