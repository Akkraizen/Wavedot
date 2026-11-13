package space.wavedot.core.domain.library

sealed interface ArtworkChange {
    data object Keep : ArtworkChange
    data object Reset : ArtworkChange
    data class Replace(val source: String) : ArtworkChange
}
