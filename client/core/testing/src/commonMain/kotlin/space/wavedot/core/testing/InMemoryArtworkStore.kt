package space.wavedot.core.testing

import space.wavedot.core.domain.library.ArtworkStore

class InMemoryArtworkStore : ArtworkStore {
    val stored = mutableSetOf<String>()
    private var next = 0

    override suspend fun import(source: String): String = "stored-${++next}-${source.substringAfterLast('/')}".also { stored += it }

    override suspend fun discard(url: String) {
        stored -= url
    }
}
