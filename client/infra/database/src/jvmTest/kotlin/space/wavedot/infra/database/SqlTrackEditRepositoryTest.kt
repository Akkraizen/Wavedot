package space.wavedot.infra.database

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import space.wavedot.core.domain.library.TrackEdit
import space.wavedot.core.testing.TestTracks
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SqlTrackEditRepositoryTest {
    private val repository = SqlTrackEditRepository(createJvmDatabase(null), Dispatchers.Unconfined)
    private val id = TestTracks.track("1").id

    @Test
    fun savesReadsAndClearsEdits() = runTest {
        val edit = TrackEdit(title = "Title", artists = listOf("A", "B"), artworkUrl = "/covers/x.png")
        repository.save(id, edit, 1)

        assertEquals(edit, repository.get(id))
        assertEquals(mapOf(id to edit), repository.observeAll().first())

        repository.save(id, TrackEdit(title = "Other"), 2)
        assertEquals(TrackEdit(title = "Other"), repository.get(id))

        repository.clear(id)
        assertNull(repository.get(id))
        assertTrue(repository.observeAll().first().isEmpty())
    }
}
