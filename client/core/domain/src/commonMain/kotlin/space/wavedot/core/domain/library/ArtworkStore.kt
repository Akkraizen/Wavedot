package space.wavedot.core.domain.library

interface ArtworkStore {
    suspend fun import(source: String): String

    suspend fun discard(url: String)
}
