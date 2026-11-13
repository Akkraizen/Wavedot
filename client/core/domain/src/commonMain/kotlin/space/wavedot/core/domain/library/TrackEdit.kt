package space.wavedot.core.domain.library

import space.wavedot.core.model.ArtistRef
import space.wavedot.core.model.Artwork
import space.wavedot.core.model.MediaId
import space.wavedot.core.model.Track

data class TrackEdit(
    val title: String? = null,
    val artists: List<String>? = null,
    val artworkUrl: String? = null,
) {
    val isEmpty: Boolean get() = title == null && artists == null && artworkUrl == null

    fun applyTo(track: Track): Track = track.copy(
        title = title ?: track.title,
        artists = artists?.map { name -> track.artists.firstOrNull { it.name == name } ?: ArtistRef(null, name) } ?: track.artists,
        artwork = artworkUrl?.let(::Artwork) ?: track.artwork,
    )
}

fun Track.withEdits(edits: Map<MediaId, TrackEdit>): Track = edits[id]?.applyTo(this) ?: this

fun List<Track>.withEdits(edits: Map<MediaId, TrackEdit>): List<Track> =
    if (edits.isEmpty()) this else map { it.withEdits(edits) }
