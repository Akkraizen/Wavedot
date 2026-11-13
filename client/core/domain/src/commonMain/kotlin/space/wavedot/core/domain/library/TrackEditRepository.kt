package space.wavedot.core.domain.library

import kotlinx.coroutines.flow.Flow
import space.wavedot.core.model.MediaId

interface TrackEditRepository {
    fun observeAll(): Flow<Map<MediaId, TrackEdit>>

    suspend fun get(id: MediaId): TrackEdit?

    suspend fun save(id: MediaId, edit: TrackEdit, at: Long)

    suspend fun clear(id: MediaId)
}
