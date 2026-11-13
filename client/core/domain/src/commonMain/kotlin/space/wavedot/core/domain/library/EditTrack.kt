package space.wavedot.core.domain.library

import space.wavedot.core.common.TimeProvider
import space.wavedot.core.model.MediaId
import space.wavedot.core.model.Track

class EditTrack(
    private val edits: TrackEditRepository,
    private val artworkStore: ArtworkStore,
    private val time: TimeProvider,
) {
    suspend operator fun invoke(shown: Track, title: String, artists: String, artwork: ArtworkChange) {
        val current = edits.get(shown.id) ?: TrackEdit()
        val typedTitle = normalize(title, MAX_TITLE_LENGTH)
        val typedArtists = artists.split(',').mapNotNull { normalize(it, MAX_ARTIST_LENGTH) }.take(MAX_ARTISTS)
        val artworkUrl = when (artwork) {
            ArtworkChange.Keep -> current.artworkUrl
            ArtworkChange.Reset -> null
            is ArtworkChange.Replace -> artworkStore.import(artwork.source)
        }
        val updated = TrackEdit(
            title = if (typedTitle == null || typedTitle == shown.title) current.title else typedTitle,
            artists = if (typedArtists.isEmpty() || typedArtists == shown.artists.map { it.name }) current.artists else typedArtists,
            artworkUrl = artworkUrl,
        )
        if (updated.isEmpty) edits.clear(shown.id) else edits.save(shown.id, updated, time.nowMillis())
        current.artworkUrl?.takeIf { it != artworkUrl }?.let { artworkStore.discard(it) }
    }

    suspend fun reset(id: MediaId) {
        val current = edits.get(id) ?: return
        edits.clear(id)
        current.artworkUrl?.let { artworkStore.discard(it) }
    }

    companion object {
        const val MAX_TITLE_LENGTH: Int = 200
        const val MAX_ARTIST_LENGTH: Int = 100
        const val MAX_ARTISTS: Int = 10
    }
}
