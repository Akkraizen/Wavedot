package space.wavedot.infra.database

import app.cash.sqldelight.coroutines.asFlow
import app.cash.sqldelight.coroutines.mapToList
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.domain.library.TrackEditRepository
import space.wavedot.core.model.MediaId
import space.wavedot.infra.database.Track_edit as TrackEditRow

class SqlTrackEditRepository(
    private val database: WavedotDatabase,
    private val dispatcher: CoroutineDispatcher,
) : TrackEditRepository {
    private val queries get() = database.trackEditQueries

    override fun observeAll(): Flow<Map<MediaId, TrackEdit>> =
        queries.selectAll().asFlow().mapToList(dispatcher).map { rows ->
            rows.mapNotNull { row -> runCatching { MediaId.parse(row.media_id) }.getOrNull()?.let { it to row.toDomain() } }.toMap()
        }

    override suspend fun get(id: MediaId): TrackEdit? = withContext(dispatcher) {
        queries.select(id.toString()).executeAsOneOrNull()?.toDomain()
    }

    override suspend fun save(id: MediaId, edit: TrackEdit, at: Long): Unit = withContext(dispatcher) {
        queries.upsert(id.toString(), edit.title, edit.artists?.let(ArtistCodec::encode), edit.artworkUrl, at)
    }

    override suspend fun clear(id: MediaId): Unit = withContext(dispatcher) {
        queries.delete(id.toString())
    }

    private fun TrackEditRow.toDomain() = TrackEdit(
        title = title,
        artists = artists?.let(ArtistCodec::decode)?.takeIf { it.isNotEmpty() },
        artworkUrl = artwork_url,
    )
}
