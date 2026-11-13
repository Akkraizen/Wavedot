package space.wavedot.core.domain.library

import space.wavedot.core.common.TimeProvider
import space.wavedot.core.common.WavedotError
import space.wavedot.core.common.WavedotException
import space.wavedot.core.model.MediaId
import space.wavedot.core.model.Track
import kotlin.uuid.ExperimentalUuidApi
import kotlin.uuid.Uuid

@OptIn(ExperimentalUuidApi::class)
class PlaylistEditor(
    private val playlists: PlaylistRepository,
    private val time: TimeProvider,
    private val artworkStore: ArtworkStore,
    private val newId: () -> String = { Uuid.random().toString() },
) {
    suspend fun create(title: String, tracks: List<Track> = emptyList()): String {
        val id = newId()
        val now = time.nowMillis()
        playlists.create(id, normalize(title, MAX_TITLE_LENGTH) ?: DEFAULT_TITLE, now)
        if (tracks.isNotEmpty()) playlists.add(id, tracks.distinctBy { it.id }, now)
        return id
    }

    suspend fun rename(id: String, title: String) {
        val normalized = normalize(title, MAX_TITLE_LENGTH) ?: return
        requireExists(id)
        playlists.rename(id, normalized, time.nowMillis())
    }

    suspend fun update(id: String, title: String, author: String, cover: ArtworkChange) {
        val current = playlists.summary(id) ?: throw notFound(id)
        val coverUrl = when (cover) {
            ArtworkChange.Keep -> current.coverUrl
            ArtworkChange.Reset -> null
            is ArtworkChange.Replace -> artworkStore.import(cover.source)
        }
        playlists.update(
            id = id,
            title = normalize(title, MAX_TITLE_LENGTH) ?: current.title,
            author = normalize(author, MAX_AUTHOR_LENGTH),
            coverUrl = coverUrl,
            at = time.nowMillis(),
        )
        current.coverUrl?.takeIf { it != coverUrl }?.let { artworkStore.discard(it) }
    }

    suspend fun delete(id: String) {
        val coverUrl = playlists.summary(id)?.coverUrl
        playlists.delete(id)
        coverUrl?.let { artworkStore.discard(it) }
    }

    suspend fun move(id: String, toIndex: Int) {
        requireExists(id)
        playlists.move(id, toIndex)
    }

    suspend fun moveTrack(id: String, trackId: MediaId, toIndex: Int) {
        requireExists(id)
        playlists.moveTrack(id, trackId, toIndex, time.nowMillis())
    }

    suspend fun add(id: String, tracks: List<Track>): Int {
        requireExists(id)
        val missing = missing(id, tracks)
        if (missing.isEmpty()) return 0
        return playlists.add(id, missing, time.nowMillis())
    }

    suspend fun remove(id: String, tracks: List<Track>) {
        if (tracks.isEmpty()) return
        playlists.remove(id, tracks.map { it.id }.toSet(), time.nowMillis())
    }

    suspend fun toggle(id: String, tracks: List<Track>): Boolean {
        requireExists(id)
        val missing = missing(id, tracks)
        return if (missing.isEmpty()) {
            remove(id, tracks)
            false
        } else {
            playlists.add(id, missing, time.nowMillis())
            true
        }
    }

    private suspend fun missing(id: String, tracks: List<Track>): List<Track> {
        val unique = tracks.distinctBy { it.id }
        val present = playlists.contained(id, unique.map { it.id })
        return unique.filter { it.id !in present }
    }

    private suspend fun requireExists(id: String) {
        if (!playlists.exists(id)) throw notFound(id)
    }

    private fun notFound(id: String) = WavedotException(WavedotError.NotFound("playlist $id"))

    companion object {
        const val DEFAULT_TITLE: String = "New playlist"
        const val MAX_TITLE_LENGTH: Int = 100
        const val MAX_AUTHOR_LENGTH: Int = 100
    }
}
