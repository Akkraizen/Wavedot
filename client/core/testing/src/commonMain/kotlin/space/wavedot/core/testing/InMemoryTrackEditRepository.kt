package space.wavedot.core.testing

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.domain.library.TrackEditRepository
import space.wavedot.core.model.MediaId

class InMemoryTrackEditRepository : TrackEditRepository {
    val edits = MutableStateFlow<Map<MediaId, TrackEdit>>(emptyMap())

    override fun observeAll(): Flow<Map<MediaId, TrackEdit>> = edits

    override suspend fun get(id: MediaId): TrackEdit? = edits.value[id]

    override suspend fun save(id: MediaId, edit: TrackEdit, at: Long) {
        edits.value = edits.value + (id to edit)
    }

    override suspend fun clear(id: MediaId) {
        edits.value = edits.value - id
    }
}
